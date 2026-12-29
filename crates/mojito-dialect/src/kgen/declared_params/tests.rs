//! What a declared parameter answers over handles is what the check's
//! `ParamDecl` answers.

use mojito_types::ct::CtValue;
use mojito_types::origin::{CallableEnvironment, Origin, OriginParamId};
use mojito_types::param_expr::{MetaTy, ParamContext, ParamId, ParamRef};
use mojito_types::types::{FuncTy, OriginMutability, ParamDecl, Ty, TyArg, TyKind};

use super::*;
use crate::kgen::func::import_generator;
use crate::kgen::param::value::import_value;
use crate::types::{import_ty_args, import_type};

fn context() -> Context {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    ctx
}

fn id(slot: usize) -> ParamId {
    ParamId::new("S", slot)
}

fn type_param(slot: usize, name: &str, variadic: bool) -> ParamDecl {
    ParamDecl::Type {
        id: id(slot),
        name: name.to_string(),
        bounds: Vec::new(),
        trait_param: None,
        callable_bound: None,
        default: None,
        infer_only: false,
        keyword_only: false,
        variadic,
        constraints: Vec::new(),
    }
}

fn value_param(slot: usize, name: &str, ty: Ty) -> ParamDecl {
    ParamDecl::Value {
        id: id(slot),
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

fn thin_function() -> Ty {
    TyKind::Func(Box::new(FuncTy {
        environment: CallableEnvironment::Thin,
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
        returns_reference: false,
        implicit_origins: 0,
        defaults: None,
    }))
    .into()
}

/// `S[m: Bool, T: AnyType, o: Origin[mut=m], n: Int]`.
fn origin_list() -> Vec<ParamDecl> {
    let mutability = ParamRef {
        id: id(0),
        name: "m".into(),
    };
    vec![
        value_param(0, "m", Ty::bool()),
        type_param(1, "T", false),
        ParamDecl::Origin {
            id: id(2),
            name: "o".to_string(),
            origin: OriginParamId(7),
            mutability: OriginMutability::Binder(mutability),
            infer_only: false,
            keyword_only: false,
            lit: false,
            mlir_origin: None,
        },
        value_param(3, "n", Ty::int()),
    ]
}

fn generator(ctx: &Context, decls: &[ParamDecl]) -> GeneratorType {
    let body = import_type(ctx, &Ty::none()).expect("imports");
    let handle = import_generator(ctx, decls, body).expect("imports");
    dyn_cast::<GeneratorType>(ctx, handle)
        .expect("a generator")
        .clone()
}

#[test]
fn a_parameter_is_what_the_check_says_it_is() {
    let ctx = context();
    let callable_and_pack = vec![
        value_param(0, "f", thin_function()),
        type_param(1, "Ts", true),
    ];
    for decls in [origin_list(), callable_and_pack] {
        let generator = generator(&ctx, &decls);
        let declared = DeclaredParams::new(&ctx, &generator);
        assert_eq!(declared.params().len(), decls.len());
        for (param, decl) in declared.params().iter().zip(&decls) {
            let name = decl.name();
            let mutability = decl.is_origin_mutability_binder(&decls);
            assert_eq!(param.is_origin(), decl.is_origin(), "{name}");
            assert_eq!(param.is_mutability, mutability, "{name}");
            let argument = decl.is_argument_binder(&decls);
            assert_eq!(param.is_argument(), argument, "{name}");
            assert_eq!(param.is_callable(&ctx), decl.binds_callables(), "{name}");
            let variadic = matches!(decl, ParamDecl::Type { variadic: true, .. });
            assert_eq!(param.is_variadic(), variadic, "{name}");
            let raw = matches!(decl, ParamDecl::Origin { lit: true, .. });
            assert_eq!(param.is_raw_origin(), raw, "{name}");
            if matches!(decl, ParamDecl::Value { .. }) {
                let unsolved = import_ty_args(&ctx, &[TyArg::unsolved(decl)]).expect("imports");
                assert_eq!([param.unsolved(&ctx)], unsolved.as_slice(), "{name}");
            }
        }
    }
}

/// A whole application, one without the origin, one a call spells, and one
/// with neither pair their arguments as the check pairs them.
#[test]
fn an_application_is_aligned_as_the_check_aligns_it() {
    let ctx = context();
    let decls = origin_list();
    let generator = generator(&ctx, &decls);
    let declared = DeclaredParams::new(&ctx, &generator);
    let whole = [
        TyArg::value(CtValue::Bool(true)),
        TyArg::Ty(Ty::int()),
        TyArg::origin(Origin::Static),
        TyArg::value(CtValue::Int(3)),
    ];
    for kept in [vec![0, 1, 2, 3], vec![0, 1, 3], vec![1, 2, 3], vec![1, 3]] {
        let arguments: Vec<_> = kept.iter().map(|index| whole[*index].clone()).collect();
        let checked: Vec<_> = ParamDecl::aligned_pairs(&decls, &arguments)
            .map(|(decl, argument)| {
                let argument = import_ty_args(&ctx, std::slice::from_ref(argument));
                (decl.id().slot as u64, argument.expect("imports").remove(0))
            })
            .collect();
        let imported = import_ty_args(&ctx, &arguments).expect("imports");
        let built: Vec<_> = declared
            .aligned(&imported)
            .into_iter()
            .map(|(param, argument)| (param.id().1, argument.clone()))
            .collect();
        assert_eq!(built, checked, "{kept:?}");
    }
}

/// An instance binds every parameter, its origin's own mutability left open
/// binds nothing, and an application that is no instance has no bindings.
#[test]
fn an_instance_binds_its_parameters() {
    let ctx = context();
    let params = ParamContext::shared();
    let generator = generator(&ctx, &origin_list());
    let declared = DeclaredParams::new(&ctx, &generator);
    let own = params.decl_ref(id(0), "m", MetaTy::bool());
    let bound = |mutability: TyArg, arguments: &[TyArg]| -> Option<TypeHandle> {
        let arguments: Vec<_> = std::iter::once(mutability)
            .chain(arguments.iter().cloned())
            .collect();
        let arguments = import_ty_args(&ctx, &arguments).expect("imports");
        let evaluator = declared.instance(&ctx, &arguments)?;
        let read: Ty = TyKind::Struct(
            mojito_types::symbol_ref::SymbolRef::new("R"),
            vec![
                TyArg::expr(own.clone()),
                TyArg::origin(Origin::Param(OriginParamId(7))),
                TyArg::expr(params.decl_ref(id(3), "n", MetaTy::int())),
            ],
        )
        .into();
        let read = import_type(&ctx, &read).expect("imports");
        Some(evaluator.rebound_type(&ctx, read).expect("replaces"))
    };
    let three = TyArg::value(CtValue::Int(3));
    let arguments = [
        TyArg::Ty(Ty::int()),
        TyArg::origin(Origin::Static),
        three.clone(),
    ];
    for mutability in [TyArg::value(CtValue::Bool(true)), TyArg::expr(own.clone())] {
        let expected = vec![
            mutability.clone(),
            TyArg::origin(Origin::Static),
            three.clone(),
        ];
        let expected =
            TyKind::Struct(mojito_types::symbol_ref::SymbolRef::new("R"), expected).into();
        let expected = import_type(&ctx, &expected).expect("imports");
        assert_eq!(bound(mutability, &arguments), Some(expected));
    }
    let known = || TyArg::value(CtValue::Bool(true));
    assert_eq!(bound(known(), &[arguments[0].clone(), three]), None);
    let open = TyArg::expr(params.decl_ref(id(3), "n", MetaTy::int()));
    let [ty, origin, _] = arguments;
    assert_eq!(bound(known(), &[ty, origin, open]), None);
}

/// A type pack beside its visible parameter, and a value pack after a type
/// parameter.
fn pack_lists() -> [Vec<ParamDecl>; 2] {
    let mut types = Vec::new();
    let any = TyArg::pack_trait(vec!["AnyType".to_string()]);
    ParamDecl::push_type_pack(&mut types, type_param(0, "Ts", true), &any);
    let mut values = vec![type_param(0, "T", false)];
    let mut visible = value_param(1, "vs", Ty::int());
    if let ParamDecl::Value { variadic, .. } = &mut visible {
        *variadic = true;
    }
    ParamDecl::push_value_pack(&mut values, visible);
    [types, values]
}

/// Each view of a list, a parameter's reference, a pack's value, and `Self`'s
/// arguments are the check's.
#[test]
fn a_list_answers_what_the_check_does() {
    let ctx = context();
    let [types, values] = pack_lists();
    for decls in [origin_list(), types, values] {
        let generator = generator(&ctx, &decls);
        let declared = DeclaredParams::new(&ctx, &generator);
        let spelled = |binder: ParamRef| (binder.id, binder.name);
        let named = |params: &DeclaredParams<'_>| -> Vec<_> {
            let params = params.params().iter();
            params.map(|param| spelled(param.reference())).collect()
        };
        let binders = |decls: &[ParamDecl]| -> Vec<_> {
            decls.iter().map(|decl| spelled(decl.binder())).collect()
        };
        let view = ParamDecl::argument_view(&decls);
        assert_eq!(named(&declared), binders(&decls));
        assert_eq!(named(&declared.argument_view()), binders(&view));
        let instance = ParamDecl::instance_view(&decls);
        assert_eq!(named(&declared.instance_view()), binders(&instance));
        assert_eq!(named(&declared.clone().past(1)), binders(&decls[1..]));
        let mutability: Vec<_> = declared
            .mutability_params()
            .map(DeclaredParam::reference)
            .collect();
        let expected: Vec<_> = ParamDecl::mutability_binders(&decls)
            .map(ParamDecl::binder)
            .collect();
        assert_eq!(mutability, expected);
        let sole = declared.sole_type_pack(&ctx).map(DeclaredParam::reference);
        let expected = ParamDecl::sole_type_pack(&decls).map(ParamDecl::binder);
        assert_eq!(sole, expected);
        assert_eq!(declared.restated_by(&declared), decls.len());
        assert_eq!(declared.restated_by(&declared.clone().past(1)), 0);
        let own = import_ty_args(&ctx, &ParamDecl::self_arguments(&decls)).expect("imports");
        assert_eq!(declared.own_arguments(&ctx), own);
        let viewed = ParamDecl::argument_view_arguments(&decls, &ParamDecl::self_arguments(&decls));
        let viewed = import_ty_args(&ctx, &viewed).expect("imports");
        assert_eq!(declared.whole_view(&own), viewed);
        for (param, decl) in declared.params().iter().zip(&decls) {
            let name = decl.name();
            assert_eq!(param.is_pack_list(), decl.is_pack_list(), "{name}");
            let value = decl
                .pack_value()
                .map(|value| import_value(&ctx, &value).expect("imports"));
            assert_eq!(param.pack_value(&ctx), value, "{name}");
            let pack = declared
                .list_pack(&ctx, param)
                .map(DeclaredParam::reference);
            assert_eq!(
                pack,
                decl.list_pack(&decls).map(ParamDecl::binder),
                "{name}"
            );
            if param.is_mutability {
                assert_eq!(
                    declared.governed_origin_position(&ctx, param),
                    ParamDecl::governing_origin_position(&decls, decl.id()),
                    "{name}"
                );
            }
        }
    }
}
