//! What each query answers of the sampled types, and of the types its case
//! builds.

use std::fmt::Write as _;
use std::sync::Arc;

use super::*;
use expect_test::{ExpectFile, expect_file};
use mojito_ast::ast::InfixOp;
use mojito_dialect::bytecode::{Section, SectionWriter, decoding, encoding};
use mojito_dialect::conformance::TYPE_OF_ALL_TYPES;
use mojito_dialect::kgen::declared_params::DeclaredParams;
use mojito_dialect::kgen::func::{FuncSignature, PayloadConvention, RegularArgument};
use mojito_dialect::kgen::param::attrs::ParamListGetAttr;
use mojito_dialect::kgen::param::list::type_list;
use mojito_dialect::kgen::param::operator;
use mojito_dialect::kgen::param_list::{ParamList, Parameter};
use mojito_dialect::kgen::pog::{PogDefault, VariadicKind};
use mojito_dialect::lit::application::declared_application;
use mojito_dialect::lit::origin::{static_at, unbound_origin};
use mojito_dialect::lit::signature::PayloadEnvironment;
use mojito_dialect::lit::types::{OriginMutSlot, OriginType};
use mojito_dialect::registered_context;
use pliron::printable::Printable;

use samples::{
    applied, binder, capturing, function, held, origin_argument, over, passing, read, reference,
    referent, signature, type_parameter,
};

mod conversions;
mod samples;

/// A query's name, and its answer.
type Flag = (&'static str, fn(AstType, &Context) -> bool);

/// The name of a query answering a type, and its answer.
type Part = (&'static str, fn(AstType, &Context) -> Option<AstType>);

const FLAGS: &[Flag] = &[
    ("non_simd_struct", |ty, ctx| {
        ty.non_simd_struct(ctx).is_some()
    }),
    ("non_pointer_struct", |ty, ctx| {
        ty.non_pointer_struct(ctx).is_some()
    }),
    ("is_bool", AstType::is_bool),
    ("is_none_type", AstType::is_none_type),
    ("is_error", AstType::is_error),
    ("is_dtype", AstType::is_dtype),
    ("is_simd_length", AstType::is_simd_length),
    ("is_address_space", AstType::is_address_space),
    ("is_nominal_string", AstType::is_nominal_string),
    ("is_simd", AstType::is_simd),
    ("is_int", AstType::is_int),
    ("is_uint", AstType::is_uint),
    ("is_float64", AstType::is_float64),
    ("has_host_scalar_value", AstType::has_host_scalar_value),
    ("is_scalar_simd", AstType::is_scalar_simd),
    ("storage_slots", |ty, ctx| ty.storage_slots(ctx).is_some()),
    ("held_vector", |ty, ctx| ty.held_vector(ctx).is_some()),
    ("simd_slots", |ty, ctx| ty.simd_slots(ctx).is_some()),
    ("is_string_literal", AstType::is_string_literal),
    ("is_int_literal", AstType::is_int_literal),
    ("is_float_literal", AstType::is_float_literal),
    ("is_numeric_literal", AstType::is_numeric_literal),
    ("is_scalar", AstType::is_scalar),
    ("is_numeric", AstType::is_numeric),
    ("is_simd_valued", AstType::is_simd_valued),
    ("is_thin_callable", AstType::is_thin_callable),
    ("splats_to", |ty, ctx| {
        ty.splats_to(ctx, &SimdDtypeSlot::Known(PayloadDtype(Dtype::Bool)))
    }),
    ("is_pointer", AstType::is_pointer),
    ("callable", |ty, ctx| ty.callable(ctx).is_some()),
    ("generic_func", |ty, ctx| ty.generic_func(ctx).is_some()),
    ("value_generator", |ty, ctx| {
        ty.value_generator(ctx).is_some()
    }),
    ("is_pack_spread", AstType::is_pack_spread),
    ("list_spread", |ty, ctx| ty.list_spread(ctx).is_some()),
    ("variadic_pack_owned", |ty, ctx| {
        ty.variadic_pack_owned(ctx) == Some(true)
    }),
    (
        "is_heterogeneous_collector",
        AstType::is_heterogeneous_collector,
    ),
    ("is_metatype", AstType::is_metatype),
    ("is_self_type", AstType::is_self_type),
    ("is_i1", AstType::is_i1),
    ("is_symbolic", AstType::is_symbolic),
    ("contains_infer", AstType::contains_infer),
    ("is_conditional", AstType::is_conditional),
    ("pack_element", |ty, ctx| ty.pack_element(ctx).is_some()),
    (
        "builtin_copy_is_value_read",
        AstType::builtin_copy_is_value_read,
    ),
    (
        "trivially_register_passable_leaf",
        AstType::trivially_register_passable_leaf,
    ),
    ("binder_read_takes_slot", AstType::binder_read_takes_slot),
];

const PARTS: &[Part] = &[
    ("list_element", AstType::list_element),
    ("set_element", AstType::set_element),
    ("optional_element", AstType::optional_element),
    ("owned_pointer_element", AstType::owned_pointer_element),
    ("dict_elements", |ty, ctx| {
        ty.dict_elements(ctx).map(|(_, value)| value)
    }),
    ("tuple_elements", |ty, ctx| {
        ty.tuple_elements(ctx)?.last().copied()
    }),
    ("array_element", AstType::array_element),
    ("simd_storage", AstType::simd_storage),
    ("pointer_element", AstType::pointer_element),
    ("address_parts", |ty, ctx| {
        ty.address_parts(ctx).map(|(element, _)| element)
    }),
    ("kgen_pointee", AstType::kgen_pointee),
    ("pointer_or_lit_ref", |ty, ctx| {
        ty.pointer_or_lit_ref(ctx)
            .map(|held| AstType(held.referent))
    }),
    ("callable_contract", AstType::callable_contract),
    ("collector_pack_spread", AstType::collector_pack_spread),
    ("conditional_parts", |ty, ctx| {
        ty.conditional_parts(ctx).map(|(_, then_ty, _)| then_ty)
    }),
    ("default_literal", |ty, ctx| {
        Some(ty.default_literal(ctx)).filter(|found| !found.is_equal_canon(ctx, ty))
    }),
    ("erase_origins", |ty, ctx| {
        Some(ty.erase_origins(ctx)).filter(|found| !found.is_equal_canon(ctx, ty))
    }),
];

/// A pointer to an `Int` in static storage.
fn static_pointer(ctx: &Context) -> AstType {
    let held = referent(
        ctx,
        static_at(ctx, false).origin,
        OriginMutSlot::Known(false),
    );
    AstType::pointer_over(ctx, &held).expect("a `Pointer`")
}

fn shown(ctx: &Context, ty: AstType) -> String {
    ty.display(PrinterContext::new(ctx)).to_string()
}

/// Each query answers yes of the samples listed under its name, and no of the
/// rest.
#[test]
fn each_flag_answers_of_the_samples() {
    let mut ctx = registered_context();
    let samples = samples::types(&mut ctx);
    let mut text = String::new();
    for (query, answer) in FLAGS {
        writeln!(text, "{query}").expect("writes");
        for sample in samples.iter().filter(|sample| answer(sample.ty, &ctx)) {
            writeln!(text, "  {}", sample.spelling).expect("writes");
        }
    }
    expect_file!["tests/flags.txt"].assert_eq(&text);
}

#[test]
fn each_part_answers_of_the_samples() {
    let mut ctx = registered_context();
    let samples = samples::types(&mut ctx);
    let mut text = String::new();
    for (query, answer) in PARTS {
        writeln!(text, "{query}").expect("writes");
        for sample in &samples {
            if let Some(part) = answer(sample.ty, &ctx) {
                writeln!(text, "  {}: {}", sample.spelling, shown(&ctx, part)).expect("writes");
            }
        }
    }
    expect_file!["tests/parts.txt"].assert_eq(&text);
}

/// The values a type holds, a line for each sample that holds one.
#[test]
fn each_value_answers_of_the_samples() {
    fn row(line: &mut Vec<String>, query: &str, value: Option<impl std::fmt::Debug>) {
        line.extend(value.map(|value| format!("{query} {value:?}")));
    }
    let mut ctx = registered_context();
    let samples = samples::types(&mut ctx);
    let ctx = &ctx;
    let step = PayloadTyArg::Val(held(ctx, PayloadValue::Dtype(PayloadDtype(Dtype::Float64))));
    let range = applied(ctx, LangItem::FloatStridedRange.name(), vec![step]);
    let mut text = String::new();
    for ty in samples.iter().map(|sample| sample.ty).chain([range]) {
        let mut line = Vec::new();
        row(&mut line, "known_simd", ty.known_simd(ctx));
        row(&mut line, "simd_shape", ty.simd_shape(ctx));
        row(&mut line, "scalar_simd_dtype", ty.scalar_simd_dtype(ctx));
        row(&mut line, "int_literal_value", ty.int_literal_value(ctx));
        row(
            &mut line,
            "float_literal_value",
            ty.float_literal_value(ctx),
        );
        row(
            &mut line,
            "length",
            ty.array_parts(ctx).map(|(_, length)| length),
        );
        row(&mut line, "scalar_range_parts", ty.scalar_range_parts(ctx));
        row(&mut line, "trait_type_bound", ty.trait_type_bound(ctx));
        let origins = Some(ty.named_origins(ctx).len()).filter(|origins| *origins > 0);
        row(&mut line, "named_origins", origins);
        if !line.is_empty() {
            writeln!(text, "{}: {}", shown(ctx, ty), line.join(", ")).expect("writes");
        }
    }
    expect_file!["tests/values.txt"].assert_eq(&text);
}

#[test]
fn a_list_and_a_pack_answer_their_elements() {
    let ctx = &registered_context();
    let (int, bool) = (AstType::int(ctx), AstType::bool(ctx));
    let list = AstType::param_list(ctx, int);
    let element = list.param_list_element(ctx).map(|element| element.0);
    assert_eq!(element, Some(int.0));
    assert!(list.runtime_pack_elements(ctx).is_none());

    let pack = AstType::runtime_pack(ctx, vec![int, bool]);
    let elements = pack.runtime_pack_elements(ctx).expect("a pack's elements");
    let elements: Vec<_> = elements.into_iter().map(|element| element.0).collect();
    assert_eq!(elements, [int.0, bool.0]);
    assert!(pack.param_list_element(ctx).is_none());

    let two = PayloadTyArg::Val(held(ctx, PayloadValue::Int(2)));
    let array = applied(
        ctx,
        LangItem::Array.linked(),
        vec![PayloadTyArg::Ty(bool.0), two],
    );
    let (element, length) = array.array_arguments(ctx).expect("an array's arguments");
    assert_eq!(element.0, bool.0);
    assert!(length.value(ctx).is_some());
    assert!(list.array_arguments(ctx).is_none());
}

#[test]
fn a_type_answers_the_parts_it_holds() {
    let ctx = &registered_context();
    let (int, bool) = (AstType::int(ctx), AstType::bool(ctx));
    let elements = || vec![int, bool];
    let handles = |parts: Option<Vec<AstType>>| {
        parts.map(|parts| parts.into_iter().map(|part| part.0).collect::<Vec<_>>())
    };
    let both = Some(vec![int.0, bool.0]);

    let storage = AstType::storage_of(ctx, elements());
    let variant = AstType::variant_of(ctx, elements());
    let pack = AstType::runtime_pack(ctx, elements());
    assert_eq!(handles(storage.storage_elements(ctx)), both);
    assert_eq!(handles(variant.variant_alternatives(ctx)), both);
    assert_eq!(handles(variant.storage_elements(ctx)), None);
    for held in [storage, variant, pack] {
        assert_eq!(handles(held.held_parts(ctx)), both);
    }
    let list = AstType(ComptimeListType::get(ctx, int.0).into());
    assert_eq!(handles(list.held_parts(ctx)), Some(vec![int.0]));
    assert_eq!(handles(int.held_parts(ctx)), None);

    let origin = static_at(ctx, false).origin;
    let reference = reference(ctx, &referent(ctx, origin, OriginMutSlot::Known(false)));
    assert_eq!(reference.referent(ctx).map(|ty| ty.0), Some(int.0));
    assert!(int.referent(ctx).is_none());
    assert!(type_parameter(ctx, &binder("f", 0, "T"), None).is_type_parameter(ctx));
    assert!(!int.is_type_parameter(ctx));
}

/// A trait's metatype gives back the traits it composes, and no other type does.
#[test]
fn a_traits_metatype_names_its_traits() {
    let ctx = registered_context();
    let traits = vec!["Copyable".to_string(), "Movable".to_string()];
    let metatype = AstType::trait_metatype(&ctx, traits.clone());
    assert_eq!(metatype.metatype_traits(&ctx), Some(traits));
    assert_eq!(AstType::int(&ctx).metatype_traits(&ctx), None);
    let all = AstType(TypeType::get(&ctx).into());
    assert_eq!(all.metatype_traits(&ctx), None);
}

/// A type shows as its source, and a closure's storage struct as the closure
/// trait the check declared for it.
#[test]
fn each_type_shows_as_its_source() {
    let mut ctx = registered_context();
    let samples = samples::types(&mut ctx);
    let ctx = &ctx;
    let mut contract = signature(ctx, &[AstType::int(ctx)], None);
    contract.arguments[0].name = "x".to_string();
    let generic = ParamList::new(ctx).closed_over(ctx, function(ctx, contract.clone()).0);
    contract.origins.environment = PayloadEnvironment::Thin;
    let plain = function(ctx, contract).0;
    let declared = |_: &Context, storage: &str| match storage {
        "$closure$1$__storage" => Some(plain),
        "$closure$2$__storage" => Some(generic),
        _ => None,
    };
    let printer = PrinterContext::with_declarations(ctx, &declared);
    let origin = || origin_argument(ctx, static_at(ctx, false).origin);
    let storages = [
        (applied(ctx, "$closure$1$__storage", vec![]), plain),
        (applied(ctx, "$closure$1$__storage", vec![origin()]), plain),
        (
            applied(ctx, "$closure$2$__storage", vec![origin()]),
            generic,
        ),
    ];
    for (storage, expected) in storages {
        let shown = storage.display(printer).to_string();
        assert!(shown.starts_with("def"), "{shown}");
        assert!(shown.contains("(x: Int) -> "), "{shown}");
        let found = storage.storage_closure_trait(ctx, printer);
        let found = found.expect("a closure's trait");
        assert!(found.is_equal_canon(ctx, AstType(expected)), "{shown}");
        let nested = AstType::list_of(ctx, storage).display(printer).to_string();
        assert_eq!(nested, format!("List[{shown}]"));
    }
    let mut text = String::new();
    for sample in &samples {
        assert!(sample.ty.storage_closure_trait(ctx, printer).is_none());
        assert_eq!(sample.ty.display(printer).to_string(), sample.spelling);
        let name = sample.ty.unqualified_name(printer);
        writeln!(text, "{}: {name}", sample.spelling).expect("writes");
    }
    expect_file!["tests/unqualified_names.txt"].assert_eq(&text);
}

/// Each sample is one type with itself alone. An instance's template and the
/// pairs whose pointers or references are compared part by part are recorded.
#[test]
fn equality_tells_the_samples_apart() {
    let mut ctx = registered_context();
    let samples = samples::types(&mut ctx);
    let mut text = String::new();
    for (at, left) in samples.iter().enumerate() {
        let asked = |rule: fn(AstType, &Context, AstType) -> bool| {
            samples::positions(samples.iter().map(|right| rule(left.ty, &ctx, right.ty)))
        };
        assert_eq!(
            asked(|left, ctx, right| left.is_equal_canon(ctx, right)),
            format!(" {at}")
        );
        let template = asked(|left, ctx, right| left.is_same_template(ctx, right));
        let parts = asked(|left, ctx, right| left.matching_pointer_parts(ctx, right).is_some());
        writeln!(
            text,
            "{at} {}: template{template}, pointer{parts}",
            left.spelling
        )
        .expect("writes");
    }
    expect_file!["tests/equality.txt"].assert_eq(&text);
}

/// A binder's name is sugar, so its two spellings are two nodes and one type.
#[test]
fn two_spellings_are_one_type() {
    let ctx = &registered_context();
    let [one, other] = ["T", "U"].map(|name| type_parameter(ctx, &binder("f", 0, name), None));
    for (one, other) in [
        (one, other),
        (AstType::list_of(ctx, one), AstType::list_of(ctx, other)),
    ] {
        assert_ne!(one.0, other.0);
        assert!(one.is_equal_canon(ctx, other));
    }
}

/// An instance's symbol is another type's than its template's, which a type
/// comparison reads as one.
#[test]
fn an_instance_is_its_template_to_a_type_comparison_alone() {
    let ctx = &registered_context();
    let int = [AstType::int(ctx)];
    let template = over(ctx, "Box", &int);
    let instance = over(ctx, "Box$mono$TInt", &int);
    assert!(!template.is_equal_canon(ctx, instance));
    assert!(template.is_same_template(ctx, instance));
}

/// A generic function's own parameter is bound in its type, so the type names
/// it nowhere, as upstream's `collectParameterReferences` answers.
#[test]
fn a_signatures_own_parameter_is_no_reference() {
    let ctx = &registered_context();
    let binders = [binder("f", 0, "T"), binder("f", 1, "U")];
    let [own, free] = [0, 1].map(|at| type_parameter(ctx, &binders[at], None));
    let mut list = ParamList::new(ctx);
    list.declare(Parameter::of_type(
        ctx,
        &binders[0],
        vec!["Copyable".to_string()],
    ));
    let func = function(ctx, signature(ctx, &[own, free], None));
    let generic = AstType(list.closed_over(ctx, func.0));
    assert!(own.names_binder(ctx, &binders[0].id));
    assert!(!generic.names_binder(ctx, &binders[0].id));
    assert!(generic.names_binder(ctx, &binders[1].id));
}

/// The type of `pick[M + 1]` names `M`, though only its argument's default
/// reads it.
#[test]
fn a_default_names_the_parameters_its_function_is_applied_to() {
    let ctx = &registered_context();
    let named = binder("f", 1, "M");
    let read = read(ctx, &named, AstType::int(ctx));
    let one = held(ctx, PayloadValue::Int(1));
    let next = operator::infix(ctx, InfixOp::Add, read, one).expect("a sum");
    let mut picking = signature(ctx, &[AstType::int(ctx)], None);
    picking.arguments[0].default = PogDefault::Declared {
        symbol: "pick".to_string(),
        arguments: vec![PayloadTyArg::Val(next)],
    };
    let picking = function(ctx, picking);
    assert!(picking.names_binder(ctx, &named.id));
    assert!(!picking.names_binder(ctx, &ParamId::new("f", 0)));
}

/// Mojo's `Pointer` is `TrivialRegisterPassable` whatever its `mut` and its
/// origin are.
#[test]
fn a_pointer_that_holds_no_reference_is_a_leaf() {
    let ctx = &registered_context();
    let ty = OriginType::get(ctx, OriginMutSlot::unsolved(ctx)).into();
    let unbound = unbound_origin(ctx, ty);
    let target_mut = read(ctx, &binder("f", 7, "target_mut"), AstType::bool(ctx));
    let space = PayloadAddressSpace::GENERIC;
    let space = mojito_dialect::lit::application::address_space_key(ctx, &space);
    let open = applied(
        ctx,
        LangItem::Pointer.linked(),
        vec![
            PayloadTyArg::Val(target_mut),
            PayloadTyArg::Ty(AstType::int(ctx).0),
            origin_argument(ctx, unbound),
            PayloadTyArg::Val(space),
        ],
    );
    let held = referent(ctx, unbound, OriginMutSlot::Known(false));
    let closed = AstType::pointer_over(ctx, &held).expect("a `Pointer`");
    for held in [open, closed] {
        let shown = shown(ctx, held);
        assert!(!held.is_pointer(ctx), "`{shown}`");
        assert!(held.trivially_register_passable_leaf(ctx), "`{shown}`");
    }
}

/// A `raises E` names `E`.
#[test]
fn a_signature_mentions_its_error() {
    let ctx = &registered_context();
    let raising = function(ctx, signature(ctx, &[], Some(AstType::bool(ctx))));
    assert!(raising.mentions(ctx, &|ty| ty.is_bool(ctx)));
    let plain = function(ctx, signature(ctx, &[], None));
    assert!(!plain.mentions(ctx, &|ty| ty.is_bool(ctx)));
}

/// A record that derives its encoding holds a type by its entry, and reads it
/// back into another context as the node built there is.
#[test]
fn a_derived_record_holds_its_types_by_entry() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Row {
        name: String,
        declared: AstType,
        element: AstType,
    }
    let source = registered_context();
    let row = Row {
        name: "x".to_string(),
        declared: AstType::int(&source),
        element: static_pointer(&source),
    };
    let mut section = SectionWriter::default();
    let record =
        encoding(&source, &mut section, || postcard::to_stdvec(&row)).expect("the row encodes");
    let section = section.finish();
    let length = section.len();
    let section =
        Arc::new(Section::new(Arc::new(section), 0..length, None).expect("a well-formed section"));
    let mut ctx = registered_context();
    let read = |ctx: &Context| {
        decoding(ctx, &section, || postcard::from_bytes::<Row>(&record))
            .map_err(|error| error.to_string())
    };
    assert!(
        read(&ctx).is_err(),
        "the context has not attached the section"
    );
    section.attach(&mut ctx);
    let read = read(&ctx).expect("the row decodes");
    assert_eq!(read.name, "x");
    assert_eq!(read.declared.0, AstType::int(&ctx).0);
    assert_eq!(read.element.0, static_pointer(&ctx).0);
    assert!(postcard::to_stdvec(&row).is_err(), "no section is written");
    assert!(
        postcard::from_bytes::<Row>(&record).is_err(),
        "no section is read"
    );
}

/// The node of each type the language names, beside its source.
#[test]
fn a_type_the_language_names_is_its_node() {
    let ctx = &registered_context();
    let (int, bool, error) = (AstType::int(ctx), AstType::bool(ctx), AstType::error(ctx));
    let text = held(ctx, PayloadValue::KgenString("text".to_string()));
    let float32 = SimdDtypeSlot::Known(PayloadDtype(Dtype::Float32));
    let literal = |value| AstType::of_literal_value(ctx, &value).expect("a literal's type");
    let named = [
        int,
        AstType::scalar(ctx, Dtype::Float64),
        bool,
        AstType::none(ctx),
        error,
        AstType::never(ctx),
        AstType::dtype(ctx),
        AstType::index(ctx),
        AstType::i1(ctx),
        AstType::ui8(ctx),
        AstType::kgen_dtype(ctx),
        AstType::scalar_storage(ctx, Dtype::Bool),
        AstType::lanes(ctx, SimdWidthSlot::Known(4), float32),
        AstType::storage_of(ctx, vec![int, bool]),
        AstType::string_literal(ctx, text),
        AstType::scalar(ctx, Dtype::UInt8).translated_vector(ctx),
        bool.translated_vector(ctx),
        AstType::list_of(ctx, int),
        AstType::simd_length(ctx),
        AstType::set_of(ctx, int, None),
        AstType::set_of(ctx, int, Some(bool)),
        AstType::dict_of(ctx, int, bool, None),
        AstType::dict_of(ctx, int, bool, Some(error)),
        AstType::tuple_of(ctx, vec![int, bool]),
        AstType::infer(ctx),
        AstType::variant_of(ctx, vec![int, bool]),
        AstType::runtime_pack(ctx, vec![int]),
        AstType::self_type(ctx),
        AstType::associated(ctx, AstType::self_type(ctx), "Element", Vec::new()),
        AstType::trait_type(ctx, vec!["Copyable".to_string()]),
        literal(PayloadValue::IntLiteral("7".to_string())),
        literal(PayloadValue::FloatLiteral("1.5".to_string())),
    ];
    let mut text = String::new();
    for ty in named {
        let node = ty.0.disp(ctx).to_string();
        writeln!(text, "{}: {}", shown(ctx, ty), node.trim_end()).expect("writes");
    }
    expect_file!["tests/named.txt"].assert_eq(&text);
    assert!(AstType::of_literal_value(ctx, &PayloadValue::Bool(true)).is_none());
}

/// Each name `__mlir_type` spells alone denotes the type it is shown as, and a
/// name outside the subset denotes none.
#[test]
fn an_mlir_name_denotes_its_type() {
    let ctx = registered_context();
    for (name, shown) in [
        ("index", "__mlir_type.index"),
        ("i1", "__mlir_type.i1"),
        ("ui8", "__mlir_type.ui8"),
        ("!kgen.dtype", "__mlir_type.`!kgen.dtype`"),
        ("!kgen.type", TYPE_OF_ALL_TYPES),
        ("!kgen.string", "__mlir_type.`!kgen.string`"),
        ("!pop.int_literal", "__mlir_type.`!pop.int_literal`"),
        ("!pop.float_literal", "__mlir_type.`!pop.float_literal`"),
        ("!kgen.deferred", "__mlir_type.`!kgen.deferred`"),
        ("!kgen.target", "__mlir_type.`!kgen.target`"),
        ("!kgen.none", "None"),
        ("!lit.origin.set", "LITOriginSet"),
        ("!kgen.scalar<bool>", "__mlir_type.`!kgen.scalar<bool>`"),
        ("!kgen.simd<4, f32>", "__mlir_type.`!kgen.simd<4, f32>`"),
        (
            "!kgen.simd<2, address>",
            "__mlir_type.`!kgen.simd<2, address>`",
        ),
        ("!pop.array<3, index>", "!pop.array<3, __mlir_type.index>"),
    ] {
        let denoted = AstType::mlir_named(&ctx, name).expect(name);
        let printer = PrinterContext::new(&ctx);
        assert_eq!(denoted.display(printer).to_string(), shown, "{name}");
    }
    for name in [
        "i7",
        "!kgen.simd<0, f32>",
        "!kgen.simd<f32>",
        "!pop.array<3>",
    ] {
        assert!(AstType::mlir_named(&ctx, name).is_none(), "{name}");
    }
}

/// A `Pointer` and a vector built from their parts are in the canonical form
/// their applications fold to.
#[test]
fn a_type_built_from_its_slots_is_its_application() {
    let mut ctx = registered_context();
    let samples = samples::types(&mut ctx);
    let sampled = |spelling: &str| {
        let sample = samples.iter().find(|sample| sample.spelling == spelling);
        sample.expect("a sample").ty.0
    };
    assert_eq!(
        static_pointer(&ctx).0,
        sampled("Pointer[Int, ImmStaticOrigin]")
    );

    let dtype = SimdDtypeSlot::Known(PayloadDtype(Dtype::Float32));
    let built = AstType::vector(&ctx, &dtype, &SimdWidthSlot::Known(4)).expect("a vector");
    assert_eq!(built.0, sampled("SIMD[DType.float32, 4]"));
    let address = AstType::vector(&ctx, &SimdDtypeSlot::Address, &SimdWidthSlot::Known(4));
    assert!(address.is_none());
}

/// A function type built from its types and what it spells beside them is the
/// node of its signature.
#[test]
fn a_spelled_function_type_is_the_node_of_its_signature() {
    let ctx = &registered_context();
    let (int, bool) = (AstType::int(ctx), AstType::bool(ctx));
    let implicit = AstType(RefType::implicit(ctx, int.0, 0, true));
    let regular = signature(ctx, &[int, bool], Some(AstType::error(ctx)));
    let mut collected = FuncSignature {
        variadic: Some((bool.0, PayloadConvention::OwnedInMem)),
        kw_variadic: Some((int.0, PayloadConvention::Unspelled)),
        ..signature(ctx, &[int], None)
    };
    collected.arguments[0].convention = PayloadConvention::Mut;
    let mut referring = signature(ctx, &[implicit], None);
    referring.arguments[0].convention = PayloadConvention::Ref;
    referring.result = implicit.0;
    referring.effects.refresult = true;
    referring.origins.implicit_origins = 1;
    let mut marked = FuncSignature {
        variadic: Some((bool.0, PayloadConvention::Unspelled)),
        positional_only: Some(1),
        keyword_only: Some(2),
        ..signature(ctx, &[int; 3], None)
    };
    for argument in &mut marked.arguments[1..] {
        argument.default = PogDefault::Elided;
    }
    marked.effects.throws = true;
    marked.origins.environment = PayloadEnvironment::Thin;
    for signature in [regular, collected, referring, marked] {
        let conventions = |argument: &RegularArgument| argument.convention.export();
        let conventions = signature.arguments.iter().map(conventions);
        let conventions = conventions.collect::<Result<Vec<_>, _>>();
        let required = |argument: &RegularArgument| argument.default == PogDefault::Absent;
        let required: Vec<bool> = signature.arguments.iter().map(required).collect();
        let names: Vec<String> = (signature.arguments.iter())
            .map(|argument| argument.name.clone())
            .collect();
        let spelled = SignatureTypes {
            arguments: (signature.arguments.iter())
                .map(|argument| AstType(argument.ty))
                .collect(),
            collector: signature.variadic.map(|(ty, _)| AstType(ty)),
            keywords: signature.kw_variadic.map(|(ty, _)| AstType(ty)),
            error: signature.error.map(AstType),
            result: Some(AstType(signature.result)),
        };
        let collector = signature.variadic.and_then(|(_, by)| by.export().ok()?);
        let contract = SpelledContract {
            arguments: SpelledArgument::list(
                &names,
                &conventions.expect("each argument spells its convention"),
                &required,
                (signature.positional_only, signature.keyword_only),
            ),
            collector,
            raises: signature.effects.throws,
            returns_reference: signature.effects.refresult,
            origins: signature.origins.clone(),
        };
        let built = AstType::function(ctx, &spelled, contract);
        assert_eq!(built.0, function(ctx, signature).0, "{}", shown(ctx, built));
    }
}

/// A pack bound as one list is spelled element by element for the structs that
/// are built so, and for no other.
#[test]
fn a_declared_application_spells_a_tuples_pack_by_element() {
    let ctx = &registered_context();
    let (int, bool) = (AstType::int(ctx), AstType::bool(ctx));
    let list = PayloadTyArg::Val(type_list(ctx, &[int.0, bool.0]));
    let visible = PayloadTyArg::Val(held(
        ctx,
        PayloadValue::Struct {
            name: LangItem::TypeList.linked().to_string(),
            fields: Vec::new(),
        },
    ));
    let bound = || vec![list.clone(), visible.clone()];
    let tuple = LangItem::Tuple.linked();
    assert_eq!(
        declared_application(ctx, tuple, bound()),
        over(ctx, tuple, &[int, bool]).0
    );
    assert_eq!(
        declared_application(ctx, "Holder", bound()),
        applied(ctx, "Holder", bound()).0
    );
}

/// A row's type reads back whole into another context.
#[test]
fn a_rows_type_reads_back_into_another_context() {
    let source = registered_context();
    let row = static_pointer(&source);
    let mut section = SectionWriter::default();
    let record =
        encoding(&source, &mut section, || postcard::to_stdvec(&row)).expect("the row encodes");
    let section = section.finish();
    let length = section.len();
    let section =
        Arc::new(Section::new(Arc::new(section), 0..length, None).expect("a well-formed section"));
    let mut ctx = registered_context();
    section.attach(&mut ctx);
    let read = decoding(&ctx, &section, || postcard::from_bytes::<AstType>(&record))
        .expect("the row decodes");
    assert_eq!(read.0, static_pointer(&ctx).0);
}

/// A row's list is the generator that declares it, and reads back whole into
/// another context.
#[test]
fn a_table_list_is_the_generator_of_its_parameters() {
    let source = registered_context();
    let count = || Parameter::of_value(&binder("S", 0, "n"), AstType::int(&source).0);
    let copyable = vec!["Copyable".to_string()];
    let element = || Parameter::of_type(&source, &binder("S", 1, "T"), copyable.clone());
    let row = declaring(&source, [count(), element()]);
    let other = declaring(&source, [count()]);
    assert!(row == declaring(&source, [count(), element()]) && row != other);
    assert_eq!((row.len(&source), row.is_empty(&source)), (2, false));
    assert!(TableParams::empty(&source).recorded(&source).is_none());
    let names = |row: &TableParams, ctx: &Context| -> Vec<String> {
        let generator = row.generator(ctx);
        let params = DeclaredParams::new(ctx, &generator);
        let ids = params.params().iter().map(|param| param.id().0.to_string());
        ids.zip(generator.params.pogs.iter())
            .map(|(owner, pog)| format!("{owner}.{}", pog.name))
            .collect()
    };
    assert_eq!(names(&row, &source), ["S.n", "S.T"]);

    let mut section = SectionWriter::default();
    let record =
        encoding(&source, &mut section, || postcard::to_stdvec(&row)).expect("the row encodes");
    let section = section.finish();
    let length = section.len();
    let section =
        Arc::new(Section::new(Arc::new(section), 0..length, None).expect("a well-formed section"));
    let mut ctx = registered_context();
    section.attach(&mut ctx);
    let read = decoding(&ctx, &section, || {
        postcard::from_bytes::<TableParams>(&record)
    })
    .expect("the row decodes");
    assert_eq!(names(&read, &ctx), ["S.n", "S.T"]);
}

/// Two declarations' signatures are one when each parameter of one stands
/// where the other's does, whatever owns and names it.
#[test]
fn a_signature_is_the_same_over_another_declarations_parameters() {
    let ctx = &registered_context();
    let int = AstType::int(ctx);
    let copyable = || vec!["Copyable".to_string()];
    let same = |(left, left_types): (TableParams, SignatureTypes),
                (right, right_types): (TableParams, SignatureTypes)| {
        left_types.are_same_over(
            ctx,
            &left.generator(ctx),
            (&right_types, &right.generator(ctx)),
        )
    };
    let takes = |ty| SignatureTypes {
        arguments: vec![ty],
        ..SignatureTypes::default()
    };

    let get = |owner: &str, index| {
        let mut pack = Parameter::of_type(ctx, &binder(owner, 0, "Us"), copyable());
        pack.pog.variadic = VariadicKind::PackVararg;
        let list = pack.declared().read(ctx);
        let index = held(ctx, PayloadValue::Int(index));
        let element = ParamListGetAttr::get(ctx, list, index, None, None).expect("an element");
        (
            declaring(ctx, [pack]),
            takes(AstType::denoted(ctx, element)),
        )
    };
    assert!(same(get("Getter.get", 1), get("S.get", 1)));
    assert!(!same(get("Getter.get", 1), get("S.get", 0)));

    let push = |owner: &str, name: &str| {
        let own = binder(owner, 0, name);
        let declared = declaring(ctx, [Parameter::of_type(ctx, &own, copyable())]);
        (declared, takes(type_parameter(ctx, &own, None)))
    };
    let none = || TableParams::empty(ctx);
    assert!(same(push("Sink.push", "H"), push("S.push", "X")));
    assert!(!same(push("Sink.push", "H"), (none(), takes(int))));

    let collects = SignatureTypes {
        collector: Some(int),
        ..SignatureTypes::default()
    };
    let keywords = SignatureTypes {
        keywords: Some(int),
        ..SignatureTypes::default()
    };
    let raises = SignatureTypes {
        error: Some(int),
        ..SignatureTypes::default()
    };
    let roles = [takes(int), collects, keywords, raises];
    for (at, left) in roles.iter().enumerate() {
        for (other, right) in roles.iter().enumerate() {
            let (left, right) = ((none(), left.clone()), (none(), right.clone()));
            assert_eq!(same(left, right), at == other, "roles {at} and {other}");
        }
    }
}

#[test]
fn a_type_parameter_answers_what_it_is() {
    let ctx = &registered_context();
    let int = AstType::int(ctx);
    let bound = function(ctx, signature(ctx, &[int], None));
    let plain = type_parameter(ctx, &binder("f", 0, "T"), None);
    let callable = type_parameter(ctx, &binder("f", 6, "F"), Some(bound));
    let pack = type_parameter(ctx, &binder("f", 4, "*Ts"), None);
    let name = |binder: Option<PayloadBinder>| binder.map(|binder| binder.name);
    assert_eq!(name(plain.type_binder(ctx)).as_deref(), Some("T"));
    assert_eq!(name(plain.unbounded_type_binder(ctx)).as_deref(), Some("T"));
    assert_eq!(name(plain.pack_binder(ctx)), None);
    assert_eq!(
        plain.type_binder_bounds(ctx),
        Some(vec!["Copyable".to_string()])
    );
    assert_eq!(name(callable.unbounded_type_binder(ctx)), None);
    let answered = callable.callable_bound(ctx).map(|ty| ty.0);
    assert_eq!(answered, Some(bound.0));
    assert_eq!(name(pack.pack_binder(ctx)).as_deref(), Some("*Ts"));
    assert_eq!(name(int.type_binder(ctx)), None);
    assert_eq!(int.type_binder_bounds(ctx), None);
}

/// A signature's types come apart by the place each has in it.
#[test]
fn a_function_type_spells_its_signature() {
    let ctx = &registered_context();
    let (int, bool, error) = (AstType::int(ctx), AstType::bool(ctx), AstType::error(ctx));
    let float64 = AstType::scalar(ctx, Dtype::Float64);
    let raising = FuncSignature {
        variadic: Some((bool.0, PayloadConvention::Unspelled)),
        result: float64.0,
        ..signature(ctx, &[int], Some(error))
    };
    let raising = function(ctx, raising);
    let func = raising.dyn_cast::<FuncType>(ctx).expect("a function type");
    let spelled = SignatureTypes::of(ctx, &func);
    let is = |ty: Option<AstType>, expected: AstType| {
        assert_eq!(ty.map(|ty| ty.0), Some(expected.0));
    };
    assert_eq!(spelled.arguments.len(), 1);
    is(spelled.arguments.first().copied(), int);
    is(spelled.collector, bool);
    is(spelled.error, error);
    is(spelled.result, float64);
}

/// The list `parameters` declare in order.
fn declaring(ctx: &Context, parameters: impl IntoIterator<Item = Parameter>) -> TableParams {
    let mut list = ParamList::new(ctx);
    for parameter in parameters {
        list.declare(parameter);
    }
    TableParams::of(ctx, list)
}
