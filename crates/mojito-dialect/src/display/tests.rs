use std::fmt::Write as _;

use expect_test::expect_file;

use super::*;
use crate::interp::StoreToMemAttr;
use crate::kgen::param::attrs::{
    CastFromBuiltinAttr, CastToBuiltinAttr, ParamOperatorAttr, SIMDSplatAttr,
};
use crate::kgen::param::struct_value::{apply, struct_value};
use crate::kgen::param::type_value::type_shape;
use crate::kgen::param::value::constant;
use crate::kgen::param::{PayloadBinder, PayloadOp, boolean, comparison};
use crate::library_names::MLIR_VALUE_FIELD;
use crate::lit::application::{address_space_key, pointer_over, vector as vector_type};
use crate::lit::attrs::{LITStructAttr, PayloadField, StructExtractAttr};
use crate::lit::origin::{TypedOrigin, mut_cast, owner_origin, static_at, step};
use crate::mlir::CmpPredicate;
use crate::named_types;
use crate::pop::attrs::{
    CastAttr, DTypeFromUI8Attr, DTypeToUI8Attr, FloatLiteralBinAttr, FloatLiteralCmpAttr,
    FloatLiteralConvertAttr, FloatLiteralIsaAttr, FloatToIntLiteralAttr, IntLiteralBinAttr,
    IntLiteralCmpAttr, IntLiteralConvertAttr, IntToFloatLiteralAttr, SIMDNegAttr,
    SIMDReduceAndAttr, SIMDReduceOrAttr, SIMDSubAttr, StringConcatAttr, StringSizeAttr,
    VariadicToArrayAttr,
};
use crate::pop::enums::{
    FloatLiteralBinKind, FloatLiteralCmpPred, FloatLiteralSpecialValues, IntLiteralBinKind,
    IntLiteralCmpPred,
};
use crate::reflected_names::unqualified_type_name;
use crate::registered_context;
use crate::samples::{
    self, applied, binder, held, int, length_of, origin, origin_argument, plain, read,
};
use crate::types::PayloadDtype;

fn text(ctx: &Context, key: ParamKey) -> String {
    source(ctx, key).to_string()
}

fn storage_type(ctx: &Context, dtype: Dtype) -> TypeHandle {
    let dtype = SimdDtypeSlot::Known(PayloadDtype(dtype));
    kgen::SimdType::get(ctx, SimdWidthSlot::Known(1), dtype).into()
}

/// `TypeList`, the value a pack's list is an instance of.
fn type_list(ctx: &Context) -> ParamKey {
    let value = PayloadValue::Struct {
        name: LangItem::TypeList.linked().to_string(),
        fields: Vec::new(),
    };
    held(ctx, value)
}

/// One operand of each type an operator's spelling turns on.
fn operands(ctx: &Context) -> Vec<ParamKey> {
    let index = mojito::IndexType::get(ctx).into();
    let named = |slot, name, ty| read(ctx, &binder("f", slot, name), ty);
    let storage = |base, dtype| {
        let read = StructExtractAttr {
            struct_value: base,
            field: MLIR_VALUE_FIELD.to_string(),
            ty: storage_type(ctx, dtype),
        };
        ParamKey::new(ctx, read)
    };
    let n = named(0, "n", named_types::int(ctx));
    let b = named(1, "b", named_types::bool(ctx));
    let held_n = storage(n, Dtype::Int);
    let cast = CastToBuiltinAttr {
        arg: held_n,
        ty: index,
    };
    vec![
        storage(b, Dtype::Bool),
        ParamKey::new(ctx, cast),
        held_n,
        n,
        b,
        named(2, "i", index),
        named(3, "bit", named_types::i1(ctx)),
        named(4, "byte", named_types::ui8(ctx)),
        named(5, "s", storage_type(ctx, Dtype::UInt8)),
        held(ctx, PayloadValue::Bool(true)),
        int(ctx, -3),
    ]
}

#[test]
fn every_sample_shows_as_its_source() {
    let mut ctx = registered_context();
    let types = samples::every_type(&mut ctx);
    let params = samples::params(&mut ctx);
    let origins = samples::origins(&mut ctx);
    let ctx = &ctx;
    for sample in types {
        assert_eq!(source(ctx, sample.node).to_string(), sample.spelling);
    }
    for sample in params {
        assert_eq!(text(ctx, sample.node), sample.spelling);
    }
    for sample in origins {
        let argument = origin_argument(ctx, sample.node);
        assert_eq!(source(ctx, &argument).to_string(), sample.spelling);
    }
}

/// Each sampled constant as a struct's argument, and as an element of a list a
/// pointer is to.
#[test]
fn held_constants_show_their_source() {
    let mut ctx = registered_context();
    let params = samples::params(&mut ctx);
    let ctx = &ctx;
    let mut shown = String::new();
    for sample in params {
        let Some(value) = sample.node.value(ctx) else {
            continue;
        };
        let list = PayloadValue::Tuple(vec![value.clone()]);
        let nested = PayloadValue::StoreToMem(vec![list]);
        let nested = constant(ctx, kgen::TypeType::get(ctx).into(), nested);
        let argument = PayloadTyArg::Val(sample.node);
        let [argument, nested] = [argument, PayloadTyArg::Val(nested)]
            .map(|argument| source(ctx, &argument).to_string());
        writeln!(shown, "{argument} | {nested}").expect("writes");
    }
    expect_file!["tests/constants.txt"].assert_eq(&shown);
}

/// Every operator over every operand, canonical or not, alone and as the
/// operand of a product.
#[test]
fn operators_show_their_source() {
    let ctx = &registered_context();
    let operands = operands(ctx);
    let node = |op, operands: Vec<ParamKey>| {
        let ty = operands[0].ty(ctx);
        let opcode = PayloadOp(op);
        ParamKey::new(
            ctx,
            ParamOperatorAttr {
                opcode,
                operands,
                ty,
            },
        )
    };
    let mut shown = String::new();
    for op in ParamOp::ALL.iter().copied() {
        writeln!(shown, "# {op:?}").expect("writes");
        for (position, first) in operands.iter().copied().enumerate() {
            let second = operands[(position + 3) % operands.len()];
            let each = [
                vec![first],
                vec![first, second],
                vec![second, first],
                vec![first, second, second],
            ];
            for operands in each {
                if !op.accepts_arity(operands.len()) {
                    continue;
                }
                let inner = node(op, operands);
                let outer = node(ParamOp::Mul, vec![first, inner]);
                writeln!(shown, "{} | {}", text(ctx, inner), text(ctx, outer)).expect("writes");
            }
        }
    }
    expect_file!["tests/operators.txt"].assert_eq(&shown);
}

/// Every operation with a class of its own over every operand, canonical or not,
/// alone and as the operand of a product.
#[test]
fn operations_show_their_source() {
    let ctx = &registered_context();
    let operands = operands(ctx);
    let ty = storage_type(ctx, Dtype::Int);
    let classes: [(&str, &dyn Fn(ParamKey) -> ParamKey); 27] = [
        ("cast_to_builtin", &|arg| {
            ParamKey::new(ctx, CastToBuiltinAttr { arg, ty })
        }),
        ("cast_from_builtin", &|arg| {
            ParamKey::new(ctx, CastFromBuiltinAttr { arg, ty })
        }),
        ("simd_splat", &|arg| {
            ParamKey::new(ctx, SIMDSplatAttr { arg, ty })
        }),
        ("string_size", &|string| {
            ParamKey::new(ctx, StringSizeAttr { string })
        }),
        ("string_concat", &|lhs| {
            let rhs = operands[3];
            ParamKey::new(ctx, StringConcatAttr { lhs, rhs })
        }),
        ("dtype_to_ui8", &|value| {
            ParamKey::new(ctx, DTypeToUI8Attr { value })
        }),
        ("dtype_from_ui8", &|value| {
            ParamKey::new(ctx, DTypeFromUI8Attr { value })
        }),
        ("float_literal_isa_nan", &|input| {
            let kind = FloatLiteralSpecialValues::Nan;
            ParamKey::new(ctx, FloatLiteralIsaAttr { kind, input })
        }),
        ("float_literal_isa_neg_zero", &|input| {
            let kind = FloatLiteralSpecialValues::NegZero;
            ParamKey::new(ctx, FloatLiteralIsaAttr { kind, input })
        }),
        ("float_literal_isa_normal", &|input| {
            let kind = FloatLiteralSpecialValues::Normal;
            ParamKey::new(ctx, FloatLiteralIsaAttr { kind, input })
        }),
        ("cast", &|arg| ParamKey::new(ctx, CastAttr { arg, ty })),
        ("int_literal_convert", &|input| {
            ParamKey::new(ctx, IntLiteralConvertAttr { ty, input })
        }),
        ("float_literal_convert", &|input| {
            ParamKey::new(ctx, FloatLiteralConvertAttr { ty, input })
        }),
        ("simd_reduce_and", &|vector| {
            ParamKey::new(ctx, SIMDReduceAndAttr { vector, ty })
        }),
        ("simd_reduce_or", &|vector| {
            ParamKey::new(ctx, SIMDReduceOrAttr { vector, ty })
        }),
        ("int_literal_bin_add", &|lhs| {
            let (rhs, oper) = (operands[3], IntLiteralBinKind::Add);
            ParamKey::new(ctx, IntLiteralBinAttr { lhs, rhs, oper })
        }),
        ("int_literal_bin_mul", &|lhs| {
            let (rhs, oper) = (operands[3], IntLiteralBinKind::Mul);
            ParamKey::new(ctx, IntLiteralBinAttr { lhs, rhs, oper })
        }),
        ("int_literal_bin_rshift", &|lhs| {
            let (rhs, oper) = (operands[3], IntLiteralBinKind::Rshift);
            ParamKey::new(ctx, IntLiteralBinAttr { lhs, rhs, oper })
        }),
        ("int_literal_cmp_gt", &|lhs| {
            let (rhs, pred) = (operands[3], IntLiteralCmpPred::Gt);
            ParamKey::new(ctx, IntLiteralCmpAttr { pred, lhs, rhs })
        }),
        ("float_literal_bin_truediv", &|lhs| {
            let (rhs, oper) = (operands[3], FloatLiteralBinKind::TrueDiv);
            ParamKey::new(ctx, FloatLiteralBinAttr { lhs, rhs, oper })
        }),
        ("float_literal_cmp_ne", &|lhs| {
            let (rhs, pred) = (operands[3], FloatLiteralCmpPred::Ne);
            ParamKey::new(ctx, FloatLiteralCmpAttr { pred, lhs, rhs })
        }),
        ("int_to_float_literal", &|input| {
            ParamKey::new(ctx, IntToFloatLiteralAttr { input })
        }),
        ("float_to_int_literal", &|input| {
            ParamKey::new(ctx, FloatToIntLiteralAttr { input })
        }),
        ("simd_neg", &|operand| {
            ParamKey::new(ctx, SIMDNegAttr { operand })
        }),
        ("simd_sub", &|lhs| {
            let rhs = operands[3];
            ParamKey::new(ctx, SIMDSubAttr { lhs, rhs })
        }),
        ("variadic_to_array", &|variadic| {
            ParamKey::new(ctx, VariadicToArrayAttr { variadic, ty })
        }),
        ("store_to_mem", &|value| {
            ParamKey::new(ctx, StoreToMemAttr { value, ty })
        }),
    ];
    let mut shown = String::new();
    for (name, class) in classes {
        writeln!(shown, "# {name}").expect("writes");
        for operand in &operands {
            let inner = class(*operand);
            let product = ParamOperatorAttr {
                opcode: PayloadOp(ParamOp::Mul),
                operands: vec![*operand, inner],
                ty: operand.ty(ctx),
            };
            let outer = ParamKey::new(ctx, product);
            writeln!(shown, "{} | {}", text(ctx, inner), text(ctx, outer)).expect("writes");
        }
    }
    expect_file!["tests/operations.txt"].assert_eq(&shown);
}

#[test]
fn an_application_shows_the_source_that_spells_it() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let any: TypeHandle = kgen::TypeType::get(ctx).into();
    let named = |slot, name, ty| read(ctx, &binder("f", slot, name), ty);
    let n = named(0, "n", int_type);
    let k = named(1, "k", int_type);
    let t = named(2, "T", any);
    let mutable = named(3, "$self_is_mut", named_types::bool(ctx));
    let space = address_space_key(ctx, &PayloadAddressSpace::Known(3));
    let list = type_list(ctx);
    let truth = held(ctx, PayloadValue::Bool(false));
    let functions = [
        "S.__add__$ov$Int",
        "S.__radd__",
        "S.__neg__",
        "S.__invert__",
        "S.__getitem__",
        "S.__getitem_param__$ov$1",
        "S.__init__$2",
        "$comptime$S.__init__$c0",
        "f",
        SCALAR_FROM_STORAGE_FUNCTION,
    ];
    let arguments = [
        vec![],
        vec![n],
        vec![n, k],
        vec![mutable, n, k],
        vec![truth, space, n, k],
        vec![type_shape(ctx, int_type, any), t, n, list, k],
    ];
    let field = PayloadField {
        name: MLIR_VALUE_FIELD.to_string(),
        value: named(5, "s", storage_type(ctx, Dtype::Int)),
    };
    let mut shown = String::new();
    for function in functions {
        for args in &arguments {
            let spelling = apply(ctx, function, args.clone(), int_type);
            let fields = vec![field.clone()];
            let made = LITStructAttr {
                fields,
                spelling,
                ty: int_type,
            };
            let made = ParamKey::new(ctx, made);
            let [made, spelling] = [made, spelling].map(|key| text(ctx, key));
            writeln!(shown, "{function}: {spelling} | {made}").expect("writes");
        }
    }
    expect_file!["tests/applications.txt"].assert_eq(&shown);
    let index = mojito::IndexType::get(ctx).into();
    let of_index = int_of_index(ctx, named(6, "i", index)).expect("an Int");
    assert_eq!(text(ctx, of_index), "Int(mlir_value=i)");
}

/// The `Bool` of a lane compare's `!=` is the negation of the one of its `==`,
/// and each negation of it still shows the call it folded from.
#[test]
fn the_negation_of_a_lane_compare_shows_the_call_it_folded_from() {
    let ctx = &registered_context();
    let bool_type = named_types::bool(ctx);
    let storage = storage_type(ctx, Dtype::Int);
    let named = |slot, name, ty| read(ctx, &binder("f", slot, name), ty);
    let [n, m] = [(0, "n"), (1, "m")].map(|(slot, name)| named(slot, name, storage));
    let b = named(2, "b", bool_type);
    let called = |function, predicate| {
        let value = comparison::simd_cmp(ctx, predicate, n, m).expect("a mask");
        let name = MLIR_VALUE_FIELD.to_string();
        let call = apply(ctx, function, vec![n, m], bool_type);
        struct_value(ctx, &[PayloadField { name, value }], call)
    };
    let not = |key| boolean::not(ctx, key).expect("a negation");
    let xor = |left, right| boolean::xor(ctx, &[left, right]).expect("an exclusive-or");
    let both = |left, right| {
        boolean::connective(ctx, ParamOp::BoolAnd, &[left, right]).expect("a conjunction")
    };
    let differ = called("differ", CmpPredicate::Ne);
    let agree = called("agree", CmpPredicate::Eq);
    assert!(order::same(ctx, differ, not(agree)));
    assert!(boolean::is_construction(ctx, differ));
    assert!(!boolean::is_construction(ctx, not(differ)));
    let respelled = apply(ctx, "alias", vec![b], bool_type);
    let shown = [
        (differ, "differ(n, m)"),
        (not(differ), "not differ(n, m)"),
        (not(not(differ)), "differ(n, m)"),
        (not(agree), "not agree(n, m)"),
        (xor(b, differ), "b ^ differ(n, m)"),
        (not(xor(b, differ)), "b ^ differ(n, m) ^ True"),
        (xor(b, not(differ)), "b ^ differ(n, m) ^ True"),
        (both(b, not(differ)), "b and not differ(n, m)"),
        (boolean::respelled(ctx, differ, respelled), "alias(b)"),
        (
            boolean::respelled(ctx, not(differ), respelled),
            "not differ(n, m)",
        ),
    ];
    for (key, expected) in shown {
        assert_eq!(text(ctx, key), expected);
    }
}

#[test]
fn a_vector_and_a_pack_show_their_arguments() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let named = |slot, name, ty| read(ctx, &binder("f", slot, name), ty);
    let width = named(1, "w", named_types::simd_length(ctx));
    let known = |dtype| SimdDtypeSlot::Known(PayloadDtype(dtype));
    let mut shown = String::new();
    for dtype in [
        known(Dtype::Int),
        known(Dtype::Bool),
        known(Dtype::Float32),
        SimdDtypeSlot::Expr(named(2, "dt", named_types::dtype(ctx))),
    ] {
        for width in [
            SimdWidthSlot::Known(1),
            SimdWidthSlot::Known(4),
            SimdWidthSlot::Expr(width),
            SimdWidthSlot::Expr(length_of(ctx, named(0, "n", int_type))),
        ] {
            let vector = vector_type(ctx, &dtype, &width).expect("a vector");
            let storage: TypeHandle = kgen::SimdType::get(ctx, width.clone(), dtype.clone()).into();
            let address: TypeHandle =
                kgen::SimdType::get(ctx, width, SimdDtypeSlot::Address).into();
            for ty in [vector, storage, address] {
                writeln!(shown, "{}", source(ctx, ty)).expect("writes");
            }
        }
    }
    let types = [int_type, named_types::bool(ctx)].map(PayloadValue::Type);
    let list = PayloadTyArg::Val(held(ctx, PayloadValue::Tuple(types.to_vec())));
    let visible = || PayloadTyArg::Val(type_list(ctx));
    let third = held(ctx, PayloadValue::PopFloatLiteral("1/3".to_string()));
    let float_literal = LangItem::FloatLiteral.linked();
    for ty in [
        applied(ctx, "P", vec![list, visible(), PayloadTyArg::Ty(int_type)]),
        applied(ctx, "P", vec![visible()]),
        applied(ctx, float_literal, vec![PayloadTyArg::Val(third)]),
        plain(ctx, LangItem::String.linked()),
        named_types::string_literal_of(ctx, "a\"b".to_string()),
    ] {
        writeln!(shown, "{}", source(ctx, ty)).expect("writes");
    }
    expect_file!["tests/vectors.txt"].assert_eq(&shown);
}

/// Every origin held by a pointer, a reference, and a pack, at each mutability
/// and address space.
#[test]
fn origins_show_in_the_types_that_hold_them() {
    let mut ctx = registered_context();
    let origins = samples::origins(&mut ctx);
    let ctx = &ctx;
    let int_type = named_types::int(ctx);
    let deciding = PayloadBinder::from_ref(&binder("f", 7, "m"));
    let space = read(ctx, &binder("f", 8, "a"), named_types::address_space(ctx));
    let slots = [
        OriginMutSlot::Known(true),
        OriginMutSlot::Known(false),
        OriginMutSlot::of_binder(ctx, &deciding),
    ];
    let spaces = [
        PayloadAddressSpace::Known(0),
        PayloadAddressSpace::Known(3),
        PayloadAddressSpace::Known(9),
        PayloadAddressSpace::Expr(space),
    ];
    let mut shown = String::new();
    for space in &spaces {
        let raw: TypeHandle = kgen::PointerType::get(ctx, int_type, space.clone()).into();
        writeln!(shown, "{}", source(ctx, raw)).expect("writes");
    }
    for sample in origins {
        writeln!(shown, "# {}", sample.shown()).expect("writes");
        for slot in &slots {
            for space in &spaces {
                let origin = TypedOrigin::new(ctx, sample.node, slot.clone());
                let held = lit::RefType::get(ctx, int_type, origin, space.clone());
                let pointer = pointer_over(ctx, &held.deref(ctx)).expect("a pointer");
                let reference: TypeHandle = held.into();
                let [pointer, reference] = [pointer, reference].map(|ty| source(ctx, ty));
                writeln!(shown, "{pointer} | {reference}").expect("writes");
            }
            let origin = TypedOrigin::new(ctx, sample.node, slot.clone());
            let elements = vec![int_type, named_types::bool(ctx)];
            let pack: TypeHandle = lit::RefPackType::get(ctx, elements, origin).into();
            writeln!(shown, "{}", source(ctx, pack)).expect("writes");
        }
    }
    expect_file!["tests/origins.txt"].assert_eq(&shown);
}

/// A pass has no declaration to read a closure's trait from, so its printer
/// shows the storage struct's own symbol. A struct applied to a type is no
/// closure's storage.
#[test]
fn a_closures_storage_shows_as_its_trait_to_a_diagnostic_alone() {
    let ctx = &registered_context();
    let contract: TypeHandle = kgen::NeverType::get(ctx).into();
    let closure_trait = |_: &Context, symbol: &str| (symbol == "storage").then_some(contract);
    let diagnostic = PrinterContext::with_declarations(ctx, &closure_trait);
    let shown = |ty| {
        [
            source(ctx, ty).to_string(),
            diagnostic.source(ty).to_string(),
        ]
    };
    assert_eq!(shown(plain(ctx, "storage")), ["storage", "Never"]);
    assert_eq!(shown(plain(ctx, "other")), ["other"; 2]);
    let argument = PayloadTyArg::Ty(named_types::int(ctx));
    let applied = shown(applied(ctx, "storage", vec![argument]));
    assert_eq!(applied, ["storage[Int]"; 2]);
}

/// A node the check has no text for shows as Pliron prints it.
#[test]
fn a_type_outside_the_vocabulary_shows_as_pliron_prints_it() {
    let ctx = registered_context();
    let foreign: TypeHandle = IntegerType::get(&ctx, 7, Signedness::Signless).into();
    assert_eq!(
        source(&ctx, foreign).to_string(),
        foreign.disp(&ctx).to_string()
    );
}

/// Declarations of `Box[mut, //, T, origin]` and of a struct over a pack, with
/// the place 3 bound by `xs`, the binder 0 a struct's `o`, and the binder 1 the
/// origin of a `ref` argument `y`.
struct Declarations;

impl PrinterDeclarations for Declarations {
    fn closure_trait(&self, _: &Context, _: &str) -> Option<TypeHandle> {
        None
    }

    fn infer_only_parameters(&self, symbol: &str) -> Option<Vec<bool>> {
        (symbol == "Box").then(|| vec![true, false, false])
    }

    fn place_name(&self, owner: u32) -> Option<String> {
        (owner == 3).then(|| "xs".to_string())
    }

    fn origin_binder(&self, binder: u32) -> Option<OriginBinderName> {
        match binder {
            0 => Some(OriginBinderName::Declared("o".to_string())),
            1 => Some(OriginBinderName::Argument("y".to_string())),
            _ => None,
        }
    }
}

/// A struct whose arguments do not stand one to a parameter keeps them all.
#[test]
fn a_diagnostic_elides_the_infer_only_arguments() {
    let ctx = registered_context();
    let printer = PrinterContext::with_declarations(&ctx, &Declarations);
    let shown = |symbol: &str| {
        let ty = held_by(&ctx, symbol, static_at(&ctx, false).origin);
        [printer, printer.eliding_infer_only()].map(|printer| printer.source(ty).to_string())
    };
    assert_eq!(shown("Box"), ["Box[true, Bool]", "Box[Bool]"]);
    assert_eq!(shown("Pack"), ["Pack[true, Bool]"; 2]);
}

/// An origin shows by the names in scope. A cast shows as the origin it casts
/// only when that origin has a name, so a nameless one and its cast differ.
#[test]
fn a_diagnostic_names_the_origins_in_scope() {
    let ctx = &registered_context();
    let place = |root| owner_origin(ctx, mojito_common::owner::OwnerId(root));
    let cast = |origin| mut_cast(ctx, origin, OriginMutSlot::Known(false));
    let binder = |id| origin(ctx, id);
    let interior = |origin| {
        let segment = PayloadSeg::Interior(PayloadTag::Known("element".to_string()));
        step(ctx, origin, segment)
    };
    let printer = PrinterContext::with_declarations(ctx, &Declarations).naming_origins();
    let shown = |origin| unqualified_type_name(printer, held_by(ctx, "Box", origin));
    assert_eq!(shown(place(3)), "Box[Bool, origin_of(xs)]");
    assert_eq!(shown(place(4)), "Box[Bool, origin_of(#4)]");
    assert_eq!(
        shown(interior(place(3))),
        "Box[Bool, origin_of(xs._get_owned_interior[\"element\"])]"
    );
    assert_eq!(
        shown(interior(binder(1))),
        "Box[Bool, origin_of(y)._get_owned_interior[\"element\"]]"
    );
    assert_eq!(shown(binder(0)), "Box[Bool, o]");
    assert_eq!(shown(cast(binder(0))), "Box[Bool, o]");
    assert_eq!(shown(binder(1)), "Box[Bool, origin_of(y)]");
    assert_eq!(shown(binder(2)), "Box[Bool, origin#2]");
    assert_eq!(shown(cast(binder(2))), "Box[Bool, ImmOrigin(origin#2)]");
}

/// `symbol[True, Bool, origin]`.
fn held_by(ctx: &Context, symbol: &str, origin: OriginKey) -> TypeHandle {
    let arguments = vec![
        PayloadTyArg::Val(held(ctx, PayloadValue::Bool(true))),
        PayloadTyArg::Ty(named_types::bool(ctx)),
        origin_argument(ctx, origin),
    ];
    applied(ctx, symbol, arguments)
}
