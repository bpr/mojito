//! A type, a parameter, and an origin come back from their nodes as they were.

use super::*;
use mojito_dialect::kgen::param::value::import_value;
use mojito_types::conformance::{COMPILER_TRAITS, Conformance};
use mojito_types::origin::{OriginParamId, OriginSeg};
use mojito_types::types::OriginMutability;

/// Types with a part the shared samples have none of.
fn further_samples() -> Vec<Ty> {
    let params = ParamContext::shared();
    let mutability = ParamRef {
        id: id("f", 7),
        name: "m".into(),
    };
    let origin = Origin::Param(OriginParamId(8));
    let member = |origin| -> Ty {
        TyKind::Assoc {
            base: parameter(0, "T", None),
            name: "IteratorType".to_string(),
            args: vec![TyArg::Origin(origin, OriginKind::Origin)],
        }
        .into()
    };
    let decls = vec![
        conversions::type_decl("g", 0, "U"),
        conversions::value_decl("g", 1, "k", Ty::int()),
        ParamDecl::Origin {
            id: id("g", 2),
            origin: OriginParamId(2),
            name: "o".to_string(),
            mutability: OriginMutability::Fixed(false),
            infer_only: true,
            keyword_only: false,
            lit: false,
            mlir_origin: None,
        },
    ];
    vec![
        member(Origin::SelfParam),
        member(Origin::Of(OriginParamId(3))),
        member(Origin::immutable(origin.clone())),
        Ty::lit_ref(RefTy {
            referent: parameter(0, "T", None),
            origin: Origin::Projected(
                Box::new(origin.clone()),
                vec![OriginSeg::Field("left".to_string()), OriginSeg::AnyIndex],
            ),
            mutability: Mutability::Param(Box::new(mutability)),
            address_space: AddressSpaceSlot::GENERIC,
        }),
        pointer(Origin::union([origin, Origin::Static])),
        dependent(params.type_expr(&parameter(0, "T", None))),
        TyKind::Func(Box::new(FuncTy {
            names: vec!["a".to_string(), "b".to_string()],
            required: vec![true, false],
            variadic: Some(Ty::bool()),
            positional_only: Some(1),
            ret: Ty::float64(),
            ..func(vec![Ty::int(), Ty::bool()], Some(Ty::error()))
        }))
        .into(),
        Ty::func_generator(GenericFuncTy {
            decls,
            func: func(vec![Ty::int()], Some(Ty::error())),
        }),
    ]
}

#[test]
fn each_type_comes_back_from_its_node() {
    let ctx = registered_context();
    for ty in samples().into_iter().chain(further_samples()) {
        // A seam answers with the `Ty` it was given, so a second one makes it.
        let handle = Seam::new(&ctx).handle(&ty).expect("the type has a node");
        let seam = Seam::new(&ctx);
        let back = seam.ty(handle).expect("the node has a type");
        assert_eq!(back, ty);
        assert_eq!(back.to_string(), ty.to_string());
        assert_eq!(seam.handle(&back).expect("a node").0, handle.0, "`{ty}`");
    }
}

#[test]
fn each_part_comes_back_from_its_node() {
    let ctx = registered_context();
    let seam = Seam::new(&ctx);
    let n = read(1, "n", MetaTy::int());
    assert_eq!(seam.param(seam.key(&n).expect("a node")), Ok(n));
    let origin = Origin::union([Origin::Static, Origin::Param(OriginParamId(1))]);
    let key = seam.origin_key(&origin).expect("a node");
    assert_eq!(seam.origin(key), Ok(origin.clone()));
    let typed = seam.typed(&origin, &Mutability::Immutable).expect("a node");
    assert_eq!(seam.reference(&typed), Ok((origin, Mutability::Immutable)));
}

/// What the check builds over a use's parts is the type it would spell.
#[test]
fn a_type_is_built_over_its_parts() {
    let ctx = registered_context();
    let seam = Seam::new(&ctx);
    let elements = [Ty::int(), Ty::bool()];
    let arguments = [TyArg::Ty(Ty::int())];
    let list = seam.applied(LangItem::List.linked(), &arguments);
    assert_eq!(
        list.and_then(|list| seam.ty(list)),
        Ok(types::list_type(Ty::int()))
    );
    assert_eq!(
        seam.runtime_pack(&elements),
        Ok(TyKind::RuntimePack(elements.to_vec()).into())
    );
    assert_eq!(
        seam.tuple_storage(&elements),
        Ok(TyKind::Tuple(elements.to_vec()).into())
    );
    let reference = RefTy {
        referent: Ty::int(),
        origin: Origin::Static,
        mutability: Mutability::Immutable,
        address_space: AddressSpaceSlot::GENERIC,
    };
    assert_eq!(seam.reference_ty(&reference), Ok(Ty::lit_ref(reference)));
}

/// An overload set is a value a scope binds, which no dialect has a type for.
#[test]
fn an_overload_set_has_no_node() {
    let ctx = registered_context();
    let set: Ty = TyKind::Overload(vec![Ty::int(), Ty::bool()]).into();
    assert!(Seam::new(&ctx).handle(&set).is_err());
}

/// A conformance rule is asked of an overload set as of a function that is not
/// thin: a lifecycle trait holds, and no library trait does.
#[test]
fn an_overload_set_is_asked_as_a_function() {
    let ctx = registered_context();
    let seam = Seam::new(&ctx);
    assert_eq!(seam.asked(&Ty::int()).0, handle(&ctx, &Ty::int()).0);
    let set = seam.asked(&TyKind::Overload(vec![Ty::int(), Ty::bool()]).into());
    let element = &mut |_: AstType, _: &str| unreachable!("a function has no element");
    for name in COMPILER_TRAITS {
        let answer = set.leaf_conformance(&ctx, name, element);
        assert_eq!(answer, Some(Conformance::Proven), "`{name}`");
    }
    for item in [
        LangItem::Boolable,
        LangItem::Writable,
        LangItem::Defaultable,
        LangItem::RegisterPassable,
        LangItem::TrivialRegisterPassable,
        LangItem::Sized,
    ] {
        let answer = set.modeled_conformance(&ctx, item.linked(), element);
        assert_eq!(answer, Conformance::Refuted, "`{item:?}`");
    }
    assert!(!set.is_thin_callable(&ctx));
    assert!(!set.reflects_no_conformance(&ctx));
}

/// A struct's arguments come back from its node as they were.
#[test]
fn an_applications_arguments_come_back() {
    let ctx = registered_context();
    let arguments = vec![TyArg::Ty(Ty::bool()), TyArg::value(CtValue::Bool(true))];
    let held = handle(&ctx, &applied("Box", arguments.clone()));
    let applied = held.non_pointer_struct(&ctx).expect("a struct's type");
    assert_eq!(Seam::new(&ctx).arguments(&applied.args), Ok(arguments));
}

/// A constant attribute is the constant it was built from.
#[test]
fn a_constant_comes_back_from_its_attribute() {
    let ctx = registered_context();
    let seam = Seam::new(&ctx);
    for constant in [
        CtValue::Int(3),
        CtValue::KgenString("Point".to_string()),
        CtValue::Type(Ty::int()),
        CtValue::Tuple(vec![
            CtValue::Str("left".to_string()),
            CtValue::Str("right".to_string()),
        ]),
    ] {
        let attribute = import_value(&ctx, &constant).expect("a constant of the dialects");
        assert_eq!(seam.constant(&attribute), Ok(constant));
    }
}

#[test]
fn a_type_parameter_answers_what_it_is() {
    let ctx = registered_context();
    let bound = function(vec![Ty::int()]);
    let plain = handle(&ctx, &parameter(0, "T", None));
    let callable = handle(&ctx, &parameter(6, "F", Some(bound.clone())));
    let pack = handle(&ctx, &parameter(4, "*Ts", None));
    let name = |binder: Option<PayloadBinder>| binder.map(|binder| binder.name);
    assert_eq!(name(plain.type_binder(&ctx)).as_deref(), Some("T"));
    assert_eq!(
        name(plain.unbounded_type_binder(&ctx)).as_deref(),
        Some("T")
    );
    assert_eq!(name(plain.pack_binder(&ctx)), None);
    assert_eq!(
        plain.type_binder_bounds(&ctx),
        Some(vec!["Copyable".to_string()])
    );
    assert_eq!(name(callable.unbounded_type_binder(&ctx)), None);
    let answered = callable.callable_bound(&ctx).map(|ty| ty.0);
    assert_eq!(answered, Some(handle(&ctx, &bound).0));
    assert_eq!(name(pack.pack_binder(&ctx)).as_deref(), Some("*Ts"));
    let int = handle(&ctx, &Ty::int());
    assert_eq!(name(int.type_binder(&ctx)), None);
    assert_eq!(int.type_binder_bounds(&ctx), None);
}

/// A signature's types come apart by the place each has in it.
#[test]
fn a_function_type_spells_its_signature() {
    let ctx = registered_context();
    let raising: Ty = TyKind::Func(Box::new(FuncTy {
        variadic: Some(Ty::bool()),
        ret: Ty::float64(),
        ..func(vec![Ty::int()], Some(Ty::error()))
    }))
    .into();
    let held = handle(&ctx, &raising);
    let func = held.dyn_cast::<FuncType>(&ctx).expect("a function type");
    let spelled = SignatureTypes::of(&ctx, &func);
    let is = |ty: Option<AstType>, expected: Ty| {
        assert_eq!(ty.map(|ty| ty.0), Some(handle(&ctx, &expected).0));
    };
    assert_eq!(spelled.arguments.len(), 1);
    is(spelled.arguments.first().copied(), Ty::int());
    is(spelled.collector, Ty::bool());
    is(spelled.error, Ty::error());
    is(spelled.result, Ty::float64());
}
