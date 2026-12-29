//! Each query over a type's handle answers as `Ty`'s does over the type, or as
//! its case says where the handle's answer is upstream's and `Ty`'s is not.

use super::*;
use mojito_ast::ast::ArgConvention;
use mojito_dialect::bytecode::{Section, SectionWriter, decoding, encoding};
use mojito_dialect::kgen::declared_params::DeclaredParams;
use mojito_dialect::kgen::param::value::import_value;
use mojito_dialect::lit::application::declared_application;
use mojito_dialect::lit::signature::FnOriginMetadata;
use mojito_dialect::registered_context;
use mojito_dialect::types::{import_ty_args, import_type};
use mojito_types::closure_trait::{self, ClosureTraits, declare_closure_trait};
use mojito_types::conformance;
use mojito_types::ct::{CtValue, FuncSymbolRef};
use mojito_types::origin::{CallableEnvironment, Mutability, Origin, RefTy};
use mojito_types::param_expr::{MetaTy, ParamContext, ParamExpr, ParamRef};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    self as types, AddressSpaceSlot, DependentType, FuncTy, GenericFuncTy, OriginKind, ParamDecl,
    SimdDtype, SimdWidth, Ty, TyArg, TyKind,
};

use std::sync::Arc;

mod conversions;
mod seam;

/// A flag query's name, `Ty`'s answer, and the handle's.
type Flag = (&'static str, fn(&Ty) -> bool, fn(AstType, &Context) -> bool);

/// The name of a query answering a type, `Ty`'s answer, and the handle's.
type Part = (
    &'static str,
    fn(&Ty) -> Option<Ty>,
    fn(AstType, &Context) -> Option<AstType>,
);

const FLAGS: &[Flag] = &[
    (
        "non_simd_struct",
        |ty| ty.kind().is_non_simd_struct(),
        |ty, ctx| ty.non_simd_struct(ctx).is_some(),
    ),
    (
        "non_pointer_struct",
        |ty| ty.kind().is_non_pointer_struct(),
        |ty, ctx| ty.non_pointer_struct(ctx).is_some(),
    ),
    ("is_bool", |ty| ty.is_bool(), AstType::is_bool),
    (
        "is_none_type",
        |ty| ty.is_none_type(),
        AstType::is_none_type,
    ),
    ("is_error", |ty| ty.is_error(), AstType::is_error),
    ("is_dtype", types::is_dtype, AstType::is_dtype),
    (
        "is_simd_length",
        types::is_simd_length,
        AstType::is_simd_length,
    ),
    (
        "is_address_space",
        types::is_address_space,
        AstType::is_address_space,
    ),
    (
        "is_nominal_string",
        |ty| types::is_nominal_string(ty),
        AstType::is_nominal_string,
    ),
    ("is_simd", |ty| ty.kind().is_simd(), AstType::is_simd),
    ("is_int", |ty| ty.is_int(), AstType::is_int),
    ("is_uint", |ty| ty.is_uint(), AstType::is_uint),
    ("is_float64", |ty| ty.is_float64(), AstType::is_float64),
    (
        "has_host_scalar_value",
        |ty| types::has_host_scalar_value(ty),
        AstType::has_host_scalar_value,
    ),
    (
        "is_scalar_simd",
        |ty| types::is_scalar_simd(ty),
        AstType::is_scalar_simd,
    ),
    (
        "storage_slots",
        |ty| types::kgen_simd_slots(ty).is_some(),
        |ty, ctx| ty.storage_slots(ctx).is_some(),
    ),
    (
        "held_vector",
        |ty| types::storage_value_ty(ty).kind().is_simd(),
        |ty, ctx| ty.held_vector(ctx).is_some(),
    ),
    (
        "simd_slots",
        |ty| types::simd_slots(ty).is_some(),
        |ty, ctx| ty.simd_slots(ctx).is_some(),
    ),
    (
        "is_string_literal",
        |ty| ty.is_string_literal(),
        AstType::is_string_literal,
    ),
    (
        "is_int_literal",
        |ty| ty.is_int_literal(),
        AstType::is_int_literal,
    ),
    (
        "is_float_literal",
        |ty| ty.is_float_literal(),
        AstType::is_float_literal,
    ),
    (
        "is_numeric_literal",
        |ty| ty.kind().is_numeric_literal(),
        AstType::is_numeric_literal,
    ),
    ("is_scalar", conformance::is_scalar, AstType::is_scalar),
    ("is_numeric", conformance::is_numeric, AstType::is_numeric),
    (
        "is_simd_valued",
        |ty| ty.kind().is_simd() || types::simd_shape(ty).is_some(),
        AstType::is_simd_valued,
    ),
    (
        "is_thin_callable",
        |ty| {
            (ty.kind().callable()).is_some_and(|func| func.environment == CallableEnvironment::Thin)
        },
        AstType::is_thin_callable,
    ),
    (
        "splats_to",
        |ty| types::splats_to(ty, &SimdDtype::Known(Dtype::Bool)),
        |ty, ctx| ty.splats_to(ctx, &SimdDtypeSlot::Known(PayloadDtype(Dtype::Bool))),
    ),
    ("is_pointer", |ty| ty.is_pointer(), AstType::is_pointer),
    (
        "callable",
        |ty| ty.kind().callable().is_some(),
        |ty, ctx| ty.callable(ctx).is_some(),
    ),
    (
        "generic_func",
        |ty| ty.as_generic_func().is_some(),
        |ty, ctx| ty.generic_func(ctx).is_some(),
    ),
    (
        "value_generator",
        |ty| ty.as_generator().is_some(),
        |ty, ctx| ty.value_generator(ctx).is_some(),
    ),
    (
        "is_pack_spread",
        |ty| types::pack_spread(std::slice::from_ref(ty)).is_some(),
        AstType::is_pack_spread,
    ),
    (
        "list_spread",
        |ty| types::list_spread(ty).is_some(),
        |ty, ctx| ty.list_spread(ctx).is_some(),
    ),
    (
        "variadic_pack_owned",
        |ty| types::variadic_pack_owned(ty) == Some(true),
        |ty, ctx| ty.variadic_pack_owned(ctx) == Some(true),
    ),
    (
        "is_heterogeneous_collector",
        types::is_heterogeneous_collector,
        AstType::is_heterogeneous_collector,
    ),
    ("is_metatype", types::is_metatype, AstType::is_metatype),
    (
        "is_self_type",
        |ty| matches!(ty.kind(), TyKind::SelfType),
        AstType::is_self_type,
    ),
    (
        "is_i1",
        |ty| matches!(ty.kind(), TyKind::I1),
        AstType::is_i1,
    ),
    ("is_symbolic", types::is_symbolic, AstType::is_symbolic),
    (
        "contains_infer",
        types::contains_infer,
        AstType::contains_infer,
    ),
    (
        "is_conditional",
        |ty| ty.kind().is_conditional(),
        AstType::is_conditional,
    ),
    (
        "pack_element",
        |ty| {
            matches!(ty.kind(), TyKind::Dependent(dependent)
                if dependent.pack_element().is_some())
        },
        |ty, ctx| ty.pack_element(ctx).is_some(),
    ),
    (
        "builtin_copy_is_value_read",
        |ty| types::builtin_copy_is_value_read(ty),
        AstType::builtin_copy_is_value_read,
    ),
    (
        "trivially_register_passable_leaf",
        |ty| types::trivially_register_passable_leaf(ty),
        AstType::trivially_register_passable_leaf,
    ),
    (
        "binder_read_takes_slot",
        |ty| types::binder_read_takes_slot(ty),
        AstType::binder_read_takes_slot,
    ),
];

const PARTS: &[Part] = &[
    (
        "list_element",
        |ty| types::list_element(ty).cloned(),
        AstType::list_element,
    ),
    (
        "set_element",
        |ty| types::set_element(ty).cloned(),
        AstType::set_element,
    ),
    (
        "optional_element",
        |ty| types::optional_element(ty).cloned(),
        AstType::optional_element,
    ),
    (
        "owned_pointer_element",
        |ty| types::owned_pointer_element(ty).cloned(),
        AstType::owned_pointer_element,
    ),
    (
        "dict_elements",
        |ty| types::dict_elements(ty).map(|(_, value)| value.clone()),
        |ty, ctx| ty.dict_elements(ctx).map(|(_, value)| value),
    ),
    (
        "tuple_elements",
        |ty| types::tuple_elements(ty)?.last().copied().cloned(),
        |ty, ctx| ty.tuple_elements(ctx)?.last().copied(),
    ),
    (
        "array_element",
        |ty| types::array_element(ty).cloned(),
        AstType::array_element,
    ),
    ("simd_storage", types::simd_storage, AstType::simd_storage),
    (
        "pointer_element",
        |ty| ty.pointer_element().cloned(),
        AstType::pointer_element,
    ),
    (
        "address_parts",
        |ty| {
            ty.kind()
                .address_parts()
                .map(|(element, _)| element.clone())
        },
        |ty, ctx| ty.address_parts(ctx).map(|(element, _)| element),
    ),
    (
        "kgen_pointee",
        |ty| ty.kind().kgen_pointee().cloned(),
        AstType::kgen_pointee,
    ),
    (
        "pointer_or_lit_ref",
        |ty| ty.kind().pointer_or_lit_ref().map(|held| held.referent),
        |ty, ctx| {
            ty.pointer_or_lit_ref(ctx)
                .map(|held| AstType(held.referent))
        },
    ),
    (
        "callable_contract",
        |ty| types::callable_contract_ty(ty).cloned(),
        AstType::callable_contract,
    ),
    (
        "collector_pack_spread",
        |ty| types::collector_pack_spread(ty).cloned(),
        AstType::collector_pack_spread,
    ),
    (
        "conditional_parts",
        |ty| match ty.kind() {
            TyKind::Dependent(dependent) => {
                dependent.conditional_parts().map(|(_, then_ty, _)| then_ty)
            }
            _ => None,
        },
        |ty, ctx| ty.conditional_parts(ctx).map(|(_, then_ty, _)| then_ty),
    ),
    (
        "default_literal",
        |ty| Some(types::default_literal(ty)).filter(|found| found != ty),
        |ty, ctx| Some(ty.default_literal(ctx)).filter(|found| !found.is_equal_canon(ctx, ty)),
    ),
    (
        "erase_origins",
        |ty| Some(types::erase_origins(ty)).filter(|found| found != ty),
        |ty, ctx| Some(ty.erase_origins(ctx)).filter(|found| !found.is_equal_canon(ctx, ty)),
    ),
];

fn id(owner: &str, slot: usize) -> ParamId {
    ParamId::new(owner, slot)
}

fn parameter(slot: usize, name: &str, callable_bound: Option<Ty>) -> Ty {
    TyKind::Param {
        binder: ParamRef {
            id: id("f", slot),
            name: name.into(),
        },
        bounds: vec!["Copyable".to_string()],
        callable_bound,
        trait_param: None,
    }
    .into()
}

fn func(params: Vec<Ty>, error: Option<Ty>) -> FuncTy {
    let count = params.len();
    FuncTy {
        environment: CallableEnvironment::default(),
        params,
        names: (0..count).map(|at| format!("x{at}")).collect(),
        ret: Ty::none(),
        required: vec![true; count],
        variadic: None,
        variadic_convention: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        raises: error.is_some(),
        error,
        conventions: vec![None; count],
        returns_reference: false,
        implicit_origins: 0,
        defaults: None,
    }
}

fn function(params: Vec<Ty>) -> Ty {
    TyKind::Func(Box::new(func(params, None))).into()
}

/// The type of a function whose one argument takes the default `symbol`
/// declares, at `arguments`.
fn defaulted(symbol: &str, arguments: Vec<TyArg>) -> Ty {
    TyKind::Func(Box::new(FuncTy {
        required: vec![false],
        defaults: Some(Box::new(FuncSymbolRef {
            symbol: SymbolRef::new(symbol),
            arguments,
        })),
        ..func(vec![Ty::int()], None)
    }))
    .into()
}

fn read(slot: usize, name: &str, meta: MetaTy) -> ParamExpr {
    ParamContext::shared().decl_ref(id("f", slot), name, meta)
}

fn dependent(expr: ParamExpr) -> Ty {
    TyKind::Dependent(DependentType::Parameter(expr)).into()
}

fn applied(name: &str, arguments: Vec<TyArg>) -> Ty {
    TyKind::Struct(SymbolRef::new(name), arguments).into()
}

fn vector(dtype: SimdDtype, lanes: i64) -> Ty {
    types::simd_ty_from_slots(dtype, SimdWidth::Known(lanes)).expect("a vector")
}

fn pointer(origin: Origin) -> Ty {
    Ty::pointer(
        Ty::int(),
        origin,
        &Mutability::Immutable,
        AddressSpaceSlot::GENERIC,
    )
}

/// `Int if b else Float64` over an open `b`.
fn conditional() -> Ty {
    let params = ParamContext::shared();
    let arms = [
        read(5, "b", MetaTy::bool()),
        params.type_expr(&Ty::int()),
        params.type_expr(&Ty::float64()),
    ];
    dependent(params.op(ParamOp::Cond, &arms).expect("a conditional"))
}

/// Types on which each query answers yes at least once and no at least once.
fn samples() -> Vec<Ty> {
    let params = ParamContext::shared();
    let n = read(1, "n", MetaTy::int());
    let dtype = read(2, "dt", MetaTy::value(types::nominal_type("DType", vec![])));
    let types_list = read(3, "Ts", MetaTy::ParamList(Box::new(MetaTy::Type)));
    let pack = parameter(4, "*Ts", None);
    let flag = |value| TyArg::value(CtValue::Bool(value));
    vec![
        Ty::none(),
        types::nominal_type(LangItem::NoneType.linked(), vec![]),
        Ty::infer(),
        Ty::self_type(),
        Ty::int(),
        Ty::uint(),
        Ty::float64(),
        Ty::bool(),
        Ty::error(),
        Ty::index(),
        TyKind::I1.into(),
        types::nominal_type("DType", vec![]),
        types::simd_length_ty(),
        types::address_space_ty(),
        types::nominal_type(LangItem::String.linked(), vec![]),
        vector(SimdDtype::Known(Dtype::Bool), 1),
        vector(SimdDtype::Known(Dtype::Float32), 4),
        vector(SimdDtype::Expr(dtype), 1),
        types::kgen_simd_ty(Dtype::Int, 1),
        Ty::string_literal_of("text"),
        Ty::int_literal_of(&IntLiteral::from(7)),
        Ty::float_literal_of(&FloatLiteral::from_int(&IntLiteral::from(7))),
        types::list_type(Ty::int_literal_of(&IntLiteral::from(7))),
        types::nominal_type("std$collections$list$List", vec![Ty::bool()]),
        types::set_type(Ty::int()),
        types::set_type_with(Ty::int(), Ty::bool()),
        types::dict_type(Ty::int(), Ty::bool()),
        types::nominal_type(LangItem::Optional.linked(), vec![Ty::int()]),
        types::nominal_type(LangItem::OwnedPointer.name(), vec![Ty::int()]),
        types::tuple_type(vec![Ty::int(), Ty::bool()]),
        types::array_type(Ty::bool(), 3),
        types::array_type_of(Ty::bool(), TyArg::expr(n.clone())),
        pointer(Origin::Static),
        Ty::kgen_pointer(Ty::bool(), AddressSpaceSlot::GENERIC),
        Ty::lit_ref(RefTy {
            referent: Ty::int(),
            origin: Origin::Static,
            mutability: Mutability::Immutable,
            address_space: AddressSpaceSlot::GENERIC,
        }),
        applied(
            "Holder",
            vec![TyArg::Origin(Origin::Static, OriginKind::Origin)],
        ),
        function(vec![Ty::int()]),
        TyKind::Func(Box::new(FuncTy {
            environment: CallableEnvironment::Thin,
            ..func(vec![Ty::int()], None)
        }))
        .into(),
        defaulted("use", Vec::new()),
        defaulted("times", Vec::new()),
        Ty::func_generator(GenericFuncTy {
            decls: Vec::new(),
            func: func(vec![Ty::int()], None),
        }),
        Ty::generator(Vec::new(), Ty::int()),
        Ty::generator(Vec::new(), function(vec![Ty::int()])),
        parameter(0, "T", None),
        parameter(6, "F", Some(function(vec![Ty::int()]))),
        pack.clone(),
        TyKind::VariadicPack(pack.clone()).into(),
        TyKind::RuntimePack(vec![Ty::int()]).into(),
        TyKind::Tuple(vec![pack.clone()]).into(),
        TyKind::Tuple(vec![Ty::int()]).into(),
        applied(
            LangItem::VariadicPack.linked(),
            vec![flag(true), TyArg::Ty(pack)],
        ),
        applied(LangItem::VariadicPack.linked(), vec![flag(false)]),
        dependent(types_list.clone()),
        dependent(params.list_get(&types_list, &n).expect("an element")),
        conditional(),
        TyKind::ParamList(Ty::int()).into(),
        TyKind::AnyTrait(vec!["Copyable".to_string()]).into(),
        TyKind::AnyStruct(Ty::int()).into(),
        TyKind::Trait(vec!["Copyable".to_string()]).into(),
        TyKind::TypeType.into(),
    ]
}

/// The struct metatype of a trait (`AnyStruct`), which no dialect has a type
/// for.
fn metatype_of_a_trait() -> Ty {
    let bound: Ty = TyKind::Trait(vec!["Copyable".to_string()]).into();
    TyKind::AnyStruct(bound).into()
}

fn handle(ctx: &Context, ty: &Ty) -> AstType {
    AstType(import_type(ctx, ty).unwrap_or_else(|error| panic!("`{ty}`: {error}")))
}

#[test]
fn each_flag_answers_as_tys_does() {
    let ctx = registered_context();
    for (query, of_ty, of_handle) in FLAGS {
        let mut answers = [false; 2];
        for ty in samples() {
            let expected = of_ty(&ty);
            answers[usize::from(expected)] = true;
            assert_eq!(
                of_handle(handle(&ctx, &ty), &ctx),
                expected,
                "{query} of `{ty}`"
            );
        }
        assert_eq!(answers, [true; 2], "`{query}` has a sample for each answer");
    }
}

#[test]
fn each_part_is_the_one_ty_answers() {
    let ctx = registered_context();
    for (query, of_ty, of_handle) in PARTS {
        let mut answers = [false; 2];
        for ty in samples() {
            let expected = of_ty(&ty);
            answers[usize::from(expected.is_some())] = true;
            let agrees = match (&expected, of_handle(handle(&ctx, &ty), &ctx)) {
                (None, None) => true,
                (Some(expected), Some(found)) => found.is_equal_canon(&ctx, handle(&ctx, expected)),
                _ => false,
            };
            assert!(agrees, "{query} of `{ty}` is {expected:?}");
        }
        assert_eq!(answers, [true; 2], "`{query}` has a sample for each answer");
    }
}

#[test]
fn each_value_is_the_one_ty_answers() {
    let ctx = registered_context();
    let range = applied(
        LangItem::FloatStridedRange.name(),
        vec![TyArg::value(CtValue::Dtype(Dtype::Float64))],
    );
    for ty in samples().into_iter().chain([range]) {
        let held = handle(&ctx, &ty);
        assert_eq!(held.known_simd(&ctx), ty.kind().known_simd(), "`{ty}`");
        assert_eq!(held.simd_shape(&ctx), types::simd_shape(&ty), "`{ty}`");
        assert_eq!(
            held.scalar_simd_dtype(&ctx),
            types::scalar_simd_dtype(&ty),
            "`{ty}`"
        );
        assert_eq!(
            held.int_literal_value(&ctx).as_ref(),
            ty.kind().int_literal_value(),
            "`{ty}`"
        );
        assert_eq!(
            held.float_literal_value(&ctx).as_ref(),
            ty.kind().float_literal_value(),
            "`{ty}`"
        );
        assert_eq!(
            held.array_parts(&ctx).map(|(_, length)| length),
            types::array_parts(&ty).map(|(_, length)| length),
            "`{ty}`"
        );
        assert_eq!(
            held.scalar_range_parts(&ctx),
            types::scalar_range_parts(&ty),
            "`{ty}`"
        );
        assert_eq!(
            held.trait_type_bound(&ctx).as_deref(),
            types::trait_type_bound(&ty),
            "`{ty}`"
        );
        assert_eq!(
            held.named_origins(&ctx).len(),
            types::named_origins(&ty).len(),
            "`{ty}`"
        );
    }
}

/// A trait's metatype gives back the traits it composes, and no other type does.
#[test]
fn a_list_and_a_pack_answer_their_elements() {
    let ctx = registered_context();
    let (int, bool) = (handle(&ctx, &Ty::int()), handle(&ctx, &Ty::bool()));
    let list = AstType::param_list(&ctx, int);
    assert_eq!(list.0, handle(&ctx, &TyKind::ParamList(Ty::int()).into()).0);
    let element = list.param_list_element(&ctx).map(|element| element.0);
    assert_eq!(element, Some(int.0));
    assert!(list.runtime_pack_elements(&ctx).is_none());

    let pack = TyKind::RuntimePack(vec![Ty::int(), Ty::bool()]);
    let pack = handle(&ctx, &pack.into());
    let elements = pack.runtime_pack_elements(&ctx).expect("a pack's elements");
    let elements: Vec<_> = elements.into_iter().map(|element| element.0).collect();
    assert_eq!(elements, [int.0, bool.0]);
    assert!(pack.param_list_element(&ctx).is_none());

    let array = handle(&ctx, &types::array_type(Ty::bool(), 2));
    let (element, length) = array.array_arguments(&ctx).expect("an array's arguments");
    assert_eq!(element.0, bool.0);
    assert!(length.get(&ctx).node.as_constant().is_some());
    assert!(list.array_arguments(&ctx).is_none());
}

#[test]
fn a_type_answers_the_parts_it_holds() {
    let ctx = registered_context();
    let (int, bool) = (handle(&ctx, &Ty::int()), handle(&ctx, &Ty::bool()));
    let elements = || vec![Ty::int(), Ty::bool()];
    let of = |kind: TyKind| handle(&ctx, &kind.into());
    let handles = |parts: Option<Vec<AstType>>| {
        parts.map(|parts| parts.into_iter().map(|part| part.0).collect::<Vec<_>>())
    };
    let both = Some(vec![int.0, bool.0]);

    let storage = of(TyKind::Tuple(elements()));
    let variant = of(TyKind::Variant(elements()));
    let pack = of(TyKind::RuntimePack(elements()));
    assert_eq!(handles(storage.storage_elements(&ctx)), both);
    assert_eq!(handles(variant.variant_alternatives(&ctx)), both);
    assert_eq!(handles(variant.storage_elements(&ctx)), None);
    for held in [storage, variant, pack] {
        assert_eq!(handles(held.held_parts(&ctx)), both);
    }
    let list = of(TyKind::ComptimeList(Ty::int()));
    assert_eq!(handles(list.held_parts(&ctx)), Some(vec![int.0]));
    assert_eq!(handles(int.held_parts(&ctx)), None);

    let reference = handle(
        &ctx,
        &Ty::lit_ref(RefTy {
            referent: Ty::int(),
            origin: Origin::Static,
            mutability: Mutability::Immutable,
            address_space: AddressSpaceSlot::GENERIC,
        }),
    );
    assert_eq!(reference.referent(&ctx).map(|ty| ty.0), Some(int.0));
    assert!(int.referent(&ctx).is_none());
    assert!(handle(&ctx, &parameter(0, "T", None)).is_type_parameter(&ctx));
    assert!(!int.is_type_parameter(&ctx));
}

#[test]
fn a_traits_metatype_names_its_traits() {
    let ctx = registered_context();
    let traits = vec!["Copyable".to_string(), "Movable".to_string()];
    let metatype = AstType::trait_metatype(&ctx, traits.clone());
    assert_eq!(metatype.metatype_traits(&ctx), Some(traits));
    assert_eq!(handle(&ctx, &Ty::int()).metatype_traits(&ctx), None);
    assert_eq!(
        handle(&ctx, &TyKind::TypeType.into()).metatype_traits(&ctx),
        None
    );
}

/// The diagnostic spellings are `Ty`'s, a closure's storage struct's among
/// them, which spells as the closure trait the check declared for it.
#[test]
fn each_type_shows_as_its_ty_does() {
    let _installed = ClosureTraits::install();
    let ctx = registered_context();
    let contract = |environment| {
        let mut contract = func(vec![Ty::int()], None);
        contract.names = vec!["x".to_string()];
        contract.environment = environment;
        contract
    };
    let plain: Ty = TyKind::Func(Box::new(contract(CallableEnvironment::Thin))).into();
    let generic: Ty = Ty::func_generator(GenericFuncTy {
        decls: Vec::new(),
        func: contract(CallableEnvironment::Default),
    });
    declare_closure_trait("$closure$1$__storage", &plain);
    declare_closure_trait("$closure$2$__storage", &generic);
    let declared = |ctx: &Context, storage: &str| {
        import_type(ctx, &closure_trait::closure_trait(storage)?).ok()
    };
    let printer = PrinterContext::with_declarations(&ctx, &declared);
    let origin = || TyArg::Origin(Origin::Static, OriginKind::Origin);
    let storages = [
        applied("$closure$1$__storage", vec![]),
        applied("$closure$1$__storage", vec![origin()]),
        applied("$closure$2$__storage", vec![origin()]),
    ];
    for storage in &storages {
        let shown = handle(&ctx, storage).display(printer).to_string();
        assert!(shown.starts_with("def"), "{shown}");
        assert!(shown.contains("(x: Int) -> "), "{shown}");
    }
    for ty in samples().iter().chain(&storages) {
        let expected = closure_trait::storage_closure_trait(ty);
        let found = handle(&ctx, ty).storage_closure_trait(&ctx, printer);
        assert_eq!(found.is_some(), expected.is_some(), "`{ty}`");
        let same =
            |(found, expected): (AstType, &Ty)| found.is_equal_canon(&ctx, handle(&ctx, expected));
        assert!(found.zip(expected.as_ref()).is_none_or(same), "`{ty}`");
    }
    let nested = storages.iter().map(|ty| types::list_type(ty.clone()));
    for ty in samples()
        .into_iter()
        .chain(storages.iter().cloned())
        .chain(nested)
    {
        let held = handle(&ctx, &ty);
        assert_eq!(held.display(printer).to_string(), ty.to_string());
        assert_eq!(
            held.unqualified_name(printer),
            types::unqualified_type_name(&ty),
            "`{ty}`"
        );
    }
}

/// Equality is `Ty`'s over every pair, and a pair of pointers or of references
/// is one where `Ty`'s is.
#[test]
fn equality_answers_as_tys_does() {
    let ctx = registered_context();
    let held: Vec<(Ty, AstType)> = samples()
        .into_iter()
        .map(|ty| (ty.clone(), handle(&ctx, &ty)))
        .collect();
    for (left, of_left) in &held {
        for (right, of_right) in &held {
            assert_eq!(
                of_left.is_equal_canon(&ctx, *of_right),
                left == right,
                "`{left}` and `{right}`"
            );
            assert_eq!(
                of_left.is_same_template(&ctx, *of_right),
                types::same_type(left, right),
                "`{left}` and `{right}`"
            );
            assert_eq!(
                of_left.matching_pointer_parts(&ctx, *of_right).is_some(),
                left.kind().matching_pointer_parts(right.kind()).is_some(),
                "`{left}` and `{right}`"
            );
        }
    }
}

/// A binder's name is sugar, so its two spellings are two nodes and one type.
#[test]
fn two_spellings_are_one_type() {
    let ctx = registered_context();
    for (one, other) in [
        (parameter(0, "T", None), parameter(0, "U", None)),
        (
            types::list_type(parameter(0, "T", None)),
            types::list_type(parameter(0, "U", None)),
        ),
    ] {
        let (one, other) = (handle(&ctx, &one), handle(&ctx, &other));
        assert_ne!(one.0, other.0);
        assert!(one.is_equal_canon(&ctx, other));
    }
}

/// An instance's symbol is another type's than its template's, which a type
/// comparison reads as one.
#[test]
fn an_instance_is_its_template_to_a_type_comparison_alone() {
    let ctx = registered_context();
    let template = handle(&ctx, &types::nominal_type("Box", vec![Ty::int()]));
    let instance = handle(&ctx, &types::nominal_type("Box$mono$TInt", vec![Ty::int()]));
    assert!(!template.is_equal_canon(&ctx, instance));
    assert!(template.is_same_template(&ctx, instance));
}

/// A generic function's own parameter is bound in its type, so the type names
/// it nowhere, as upstream's `collectParameterReferences` answers. `Ty`'s
/// `names_binder` reports it.
#[test]
fn a_signatures_own_parameter_is_no_reference() {
    let ctx = registered_context();
    let own = parameter(0, "T", None);
    let generic: Ty = Ty::func_generator(GenericFuncTy {
        decls: vec![ParamDecl::Type {
            id: id("f", 0),
            name: "T".to_string(),
            bounds: vec!["Copyable".to_string()],
            callable_bound: None,
            trait_param: None,
            default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        }],
        func: func(vec![own.clone(), parameter(1, "U", None)], None),
    });
    assert!(handle(&ctx, &own).names_binder(&ctx, &id("f", 0)));
    let generic = handle(&ctx, &generic);
    assert!(!generic.names_binder(&ctx, &id("f", 0)));
    assert!(generic.names_binder(&ctx, &id("f", 1)));
}

/// The type of `pick[M + 1]` names `M`, though only its argument's default
/// reads it.
#[test]
fn a_default_names_the_parameters_its_function_is_applied_to() {
    let ctx = registered_context();
    let params = ParamContext::shared();
    let one = params.constant(CtValue::Int(1)).expect("a constant");
    let next = params
        .op(ParamOp::Add, &[read(1, "M", MetaTy::int()), one])
        .expect("a sum");
    let held = handle(&ctx, &defaulted("pick", vec![TyArg::expr(next)]));
    assert!(held.names_binder(&ctx, &id("f", 1)));
    assert!(!held.names_binder(&ctx, &id("f", 0)));
}

/// Mojo's `Pointer` is `TrivialRegisterPassable` whatever its `mut` and its
/// origin are. `Ty`'s rule asks for arguments that decode to a reference.
#[test]
fn a_pointer_that_holds_no_reference_is_a_leaf() {
    let ctx = registered_context();
    let open = applied(
        LangItem::Pointer.linked(),
        vec![
            TyArg::expr(read(7, "target_mut", MetaTy::bool())),
            TyArg::Ty(Ty::int()),
            TyArg::Origin(Origin::Unbound, OriginKind::Origin),
            AddressSpaceSlot::GENERIC.argument(),
        ],
    );
    for ty in [open, pointer(Origin::Unbound)] {
        let held = handle(&ctx, &ty);
        assert!(!held.is_pointer(&ctx), "`{ty}`");
        assert!(!types::trivially_register_passable_leaf(&ty), "`{ty}`");
        assert!(held.trivially_register_passable_leaf(&ctx), "`{ty}`");
    }
}

/// A `raises E` names `E`, which `Ty`'s walk of a signature leaves out.
#[test]
fn a_signature_mentions_its_error() {
    let ctx = registered_context();
    let raising: Ty = TyKind::Func(Box::new(func(vec![], Some(Ty::bool())))).into();
    assert!(!types::mentions(&raising, &|ty| ty.is_bool()));
    assert!(handle(&ctx, &raising).mentions(&ctx, &|ty| ty.is_bool(&ctx)));
}

/// A record that derives its encoding holds a type by its entry, and reads it
/// back into another context as the node an import there is.
#[test]
fn a_derived_record_holds_its_types_by_entry() {
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Row {
        name: String,
        declared: AstType,
        element: AstType,
    }
    let source = registered_context();
    let types = [Ty::int(), pointer(Origin::Static)];
    let row = Row {
        name: "x".to_string(),
        declared: handle(&source, &types[0]),
        element: handle(&source, &types[1]),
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
    assert_eq!(read.declared.0, handle(&ctx, &types[0]).0);
    assert_eq!(read.element.0, handle(&ctx, &types[1]).0);
    assert!(postcard::to_stdvec(&row).is_err(), "no section is written");
    assert!(
        postcard::from_bytes::<Row>(&record).is_err(),
        "no section is read"
    );
}

/// Each type the language names is the node its `Ty` imports as.
#[test]
fn a_type_the_language_names_is_the_node_of_its_ty() {
    let ctx = registered_context();
    let integer = CtValue::IntLiteral(7.into());
    let float = CtValue::FloatLiteral(1.5.into());
    let text = value::constant_of(&ctx, PayloadValue::KgenString("text".to_string()))
        .expect("a string is a constant");
    let named = [
        (AstType::int(&ctx), Ty::int()),
        (AstType::scalar(&ctx, Dtype::Float64), Ty::float64()),
        (AstType::bool(&ctx), Ty::bool()),
        (AstType::none(&ctx), Ty::none()),
        (AstType::error(&ctx), Ty::error()),
        (AstType::never(&ctx), Ty::never()),
        (AstType::dtype(&ctx), Ty::dtype()),
        (AstType::index(&ctx), Ty::index()),
        (AstType::i1(&ctx), Ty::i1()),
        (AstType::ui8(&ctx), Ty::ui8()),
        (AstType::kgen_dtype(&ctx), Ty::kgen_dtype()),
        (
            AstType::scalar_storage(&ctx, Dtype::Bool),
            types::kgen_simd_ty(Dtype::Bool, 1),
        ),
        (
            AstType::lanes(
                &ctx,
                SimdWidthSlot::Known(4),
                SimdDtypeSlot::Known(PayloadDtype(Dtype::Float32)),
            ),
            types::kgen_simd_ty(Dtype::Float32, 4),
        ),
        (
            AstType::storage_of(&ctx, vec![AstType::int(&ctx), AstType::bool(&ctx)]),
            TyKind::Tuple(vec![Ty::int(), Ty::bool()]).into(),
        ),
        (
            AstType::string_literal(&ctx, text),
            Ty::string_literal_of("text"),
        ),
        (
            AstType::scalar(&ctx, Dtype::UInt8).translated_vector(&ctx),
            types::kgen_simd_ty(Dtype::UInt8, 1),
        ),
        (AstType::bool(&ctx).translated_vector(&ctx), Ty::bool()),
        (
            AstType::list_of(&ctx, AstType::int(&ctx)),
            types::list_type(Ty::int()),
        ),
        (AstType::simd_length(&ctx), types::simd_length_ty()),
        (
            AstType::set_of(&ctx, AstType::int(&ctx), None),
            types::set_type(Ty::int()),
        ),
        (
            AstType::set_of(&ctx, AstType::int(&ctx), Some(AstType::bool(&ctx))),
            types::set_type_with(Ty::int(), Ty::bool()),
        ),
        (
            AstType::dict_of(&ctx, AstType::int(&ctx), AstType::bool(&ctx), None),
            types::dict_type(Ty::int(), Ty::bool()),
        ),
        (
            AstType::dict_of(
                &ctx,
                AstType::int(&ctx),
                AstType::bool(&ctx),
                Some(AstType::error(&ctx)),
            ),
            types::dict_type_with(Ty::int(), Ty::bool(), Ty::error()),
        ),
        (
            AstType::tuple_of(&ctx, vec![AstType::int(&ctx), AstType::bool(&ctx)]),
            types::tuple_type(vec![Ty::int(), Ty::bool()]),
        ),
        (AstType::infer(&ctx), TyKind::Infer.into()),
        (
            AstType::variant_of(&ctx, vec![AstType::int(&ctx), AstType::bool(&ctx)]),
            TyKind::Variant(vec![Ty::int(), Ty::bool()]).into(),
        ),
        (
            AstType::runtime_pack(&ctx, vec![AstType::int(&ctx)]),
            TyKind::RuntimePack(vec![Ty::int()]).into(),
        ),
        (AstType::self_type(&ctx), TyKind::SelfType.into()),
        (
            AstType::associated(&ctx, AstType::self_type(&ctx), "Element", Vec::new()),
            TyKind::Assoc {
                base: TyKind::SelfType.into(),
                name: "Element".to_string(),
                args: Vec::new(),
            }
            .into(),
        ),
        (
            AstType::trait_type(&ctx, vec!["Copyable".to_string()]),
            TyKind::Trait(vec!["Copyable".to_string()]).into(),
        ),
    ];
    let literals = [integer, float].map(|value| {
        (
            AstType::of_literal_value(&ctx, &import_value(&ctx, &value).expect("a literal"))
                .expect("a literal's type"),
            Ty::of_literal_value(&value).expect("a literal's type"),
        )
    });
    for (built, ty) in named.into_iter().chain(literals) {
        assert_eq!(built.0, handle(&ctx, &ty).0, "{ty}");
    }
    assert!(AstType::of_literal_value(&ctx, &PayloadValue::Bool(true)).is_none());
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
        ("!kgen.type", types::TYPE_OF_ALL_TYPES),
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
    let ctx = registered_context();
    let origin = TypedOrigin::import(&ctx, &Origin::Static, &Mutability::Immutable);
    let reference = RefType {
        referent: AstType::int(&ctx).0,
        origin: origin.expect("an origin"),
        address_space: PayloadAddressSpace::Known(0),
    };
    let built = AstType::pointer_over(&ctx, &reference).expect("a `Pointer`");
    assert_eq!(built.0, handle(&ctx, &pointer(Origin::Static)).0);

    let dtype = SimdDtypeSlot::Known(PayloadDtype(Dtype::Float32));
    let built = AstType::vector(&ctx, &dtype, &SimdWidthSlot::Known(4)).expect("a vector");
    let ty = vector(SimdDtype::Known(Dtype::Float32), 4);
    assert_eq!(built.0, handle(&ctx, &ty).0);
    let address = AstType::vector(&ctx, &SimdDtypeSlot::Address, &SimdWidthSlot::Known(4));
    assert!(address.is_none());
}

/// A function type built from its types and what it spells beside them is the
/// node its `Ty` imports as.
#[test]
fn a_spelled_function_type_is_the_node_of_its_ty() {
    let ctx = registered_context();
    let reference = || Ty::lit_ref(RefTy::implicit(Ty::int(), 0, Mutability::Mutable));
    let regular = func(vec![Ty::int(), Ty::bool()], Some(Ty::error()));
    let collected = FuncTy {
        variadic: Some(Ty::bool()),
        variadic_convention: Some(ArgConvention::Var),
        kw_variadic: Some(Ty::int()),
        conventions: vec![Some(ArgConvention::Mut)],
        ..func(vec![Ty::int()], None)
    };
    let referring = FuncTy {
        conventions: vec![Some(ArgConvention::Ref)],
        ret: reference(),
        returns_reference: true,
        implicit_origins: 1,
        ..func(vec![reference()], None)
    };
    let marked = FuncTy {
        environment: CallableEnvironment::Thin,
        variadic: Some(Ty::bool()),
        names: ["a", "b", "c"].map(String::from).to_vec(),
        required: vec![true, false, false],
        conventions: vec![None; 3],
        positional_only: Some(1),
        keyword_only: Some(2),
        raises: true,
        ..func(vec![Ty::int(); 3], None)
    };
    for func in [regular, collected, referring, marked] {
        let types = |ty: &Option<Ty>| ty.as_ref().map(|ty| handle(&ctx, ty));
        let spelled = SignatureTypes {
            arguments: func.params.iter().map(|ty| handle(&ctx, ty)).collect(),
            collector: types(&func.variadic),
            keywords: types(&func.kw_variadic),
            error: types(&func.error),
            result: Some(handle(&ctx, &func.ret)),
        };
        let origins = FnOriginMetadata::import(&ctx, &func.environment, func.implicit_origins)
            .expect("the origins import");
        let contract = SpelledContract {
            arguments: SpelledArgument::list(
                &func.names,
                &func.conventions,
                &func.required,
                (func.positional_only, func.keyword_only),
            ),
            collector: func.variadic_convention,
            raises: func.raises,
            returns_reference: func.returns_reference,
            origins,
        };
        let built = AstType::function(&ctx, &spelled, contract);
        let ty: Ty = TyKind::Func(Box::new(func)).into();
        assert_eq!(built.0, handle(&ctx, &ty).0, "{ty}");
    }
}

/// A pack bound as one list is spelled element by element for the structs
/// `canonical_pack_arguments` spells it so for, and for no other.
#[test]
fn a_declared_application_spells_its_pack_as_its_ty_does() {
    let ctx = registered_context();
    let list = TyArg::type_list(vec![Ty::int(), Ty::bool()]);
    let visible = TyArg::Val(
        ParamContext::shared()
            .constant(CtValue::type_list_value())
            .expect("a visible pack is a constant"),
    );
    for name in [LangItem::Tuple.linked(), "Holder"] {
        let arguments = vec![list.clone(), visible.clone()];
        let held = import_ty_args(&ctx, &arguments).expect("the arguments import");
        let ty = applied(name, types::canonical_pack_arguments(name, arguments));
        assert_eq!(
            declared_application(&ctx, name, held),
            handle(&ctx, &ty).0,
            "{ty}"
        );
    }
}

/// A row's pair shows as its `Ty` does, reads back whole into another
/// context, and holds no type the dialects have none for.
#[test]
fn a_table_type_pairs_a_handle_with_its_ty() {
    let source = registered_context();
    let pointer = pointer(Origin::Static);
    let row = TableType::new(&source, pointer.clone()).expect("the type imports");
    assert_eq!(row.ty(), &pointer);
    assert_eq!(row.handle().0, handle(&source, &pointer).0);
    assert_eq!(
        row.handle()
            .display(PrinterContext::new(&source))
            .to_string(),
        pointer.to_string()
    );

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
        postcard::from_bytes::<TableType>(&record)
    })
    .expect("the row decodes");
    assert_eq!(read, row);
    assert_eq!(read.handle().0, handle(&ctx, &pointer).0);

    assert!(TableType::new(&source, metatype_of_a_trait()).is_err());
}

/// A row's list is the generator that declares it, reads back whole into
/// another context, and is refused when no generator declares it.
#[test]
fn a_table_list_is_the_generator_of_its_parameters() {
    let source = registered_context();
    let count = conversions::value_decl("S", 0, "n", Ty::int());
    let decls = vec![count.clone(), conversions::type_decl("S", 1, "T")];
    let row = TableParams::new(&source, &decls).expect("the list imports");
    assert_eq!(Seam::new(&source).declared(row.handle()), Ok(decls.clone()));
    let other = TableParams::new(&source, std::slice::from_ref(&count)).expect("the list imports");
    assert!(row == TableParams::new(&source, &decls).expect("the list imports") && row != other);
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

    let mut refused = count;
    if let ParamDecl::Value { ty, .. } = &mut refused {
        *ty = metatype_of_a_trait();
    }
    let refusal = TableParams::new(&source, &[refused]).expect_err("the metatype has no node");
    assert!(refusal.contains("`[n]`"), "{refusal}");
}

/// Two declarations' signatures are one when each parameter of one stands
/// where the other's does, whatever owns and names it.
#[test]
fn a_signature_is_the_same_over_another_declarations_parameters() {
    fn pack(owner: &str) -> ParamDecl {
        let mut pack = conversions::type_decl(owner, 0, "*Us");
        if let ParamDecl::Type { variadic, .. } = &mut pack {
            *variadic = true;
        }
        pack
    }
    fn element(owner: &str, index: i64) -> Ty {
        let context = ParamContext::shared();
        let element = context
            .list_get(
                &context.decl_ref(ParamId::new(owner, 0), "Us", pack(owner).binder_meta()),
                &context.constant(CtValue::Int(index)).expect("a constant"),
            )
            .expect("an element");
        TyKind::Dependent(DependentType::Parameter(element)).into()
    }
    let ctx = registered_context();
    let same = |(left, left_types): (Vec<ParamDecl>, SignatureTypes),
                (right, right_types): (Vec<ParamDecl>, SignatureTypes)| {
        let list = |decls: &[ParamDecl]| TableParams::new(&ctx, decls).expect("the list imports");
        left_types.are_same_over(
            &ctx,
            &list(&left).generator(&ctx),
            (&right_types, &list(&right).generator(&ctx)),
        )
    };
    let takes = |ty: &Ty| SignatureTypes {
        arguments: vec![handle(&ctx, ty)],
        ..SignatureTypes::default()
    };

    let get = |owner: &str, index| (vec![pack(owner)], takes(&element(owner, index)));
    assert!(same(get("Getter.get", 1), get("S.get", 1)));
    assert!(!same(get("Getter.get", 1), get("S.get", 0)));

    let push = |owner: &str, name: &str| {
        let decl = conversions::type_decl(owner, 0, name);
        (vec![decl], takes(&conversions::declared(owner, 0, name)))
    };
    assert!(same(push("Sink.push", "H"), push("S.push", "X")));
    assert!(!same(
        push("Sink.push", "H"),
        (Vec::new(), takes(&Ty::int()))
    ));

    let int = Some(handle(&ctx, &Ty::int()));
    let collects = SignatureTypes {
        collector: int,
        ..SignatureTypes::default()
    };
    let keywords = SignatureTypes {
        keywords: int,
        ..SignatureTypes::default()
    };
    let raises = SignatureTypes {
        error: int,
        ..SignatureTypes::default()
    };
    let roles = [takes(&Ty::int()), collects, keywords, raises];
    for (at, left) in roles.iter().enumerate() {
        for (other, right) in roles.iter().enumerate() {
            let (left, right) = ((Vec::new(), left.clone()), (Vec::new(), right.clone()));
            assert_eq!(same(left, right), at == other, "roles {at} and {other}");
        }
    }
}
