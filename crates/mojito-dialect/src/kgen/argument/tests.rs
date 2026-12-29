//! What an argument answers, compared with `TyArg`'s answer to the same
//! question where the check has one.

use mojito_ast::ast::Dtype;
use mojito_types::ct::{CtLane, CtValue, FuncSymbolRef};
use mojito_types::origin::{CallableEnvironment, Origin, OriginParamId};
use mojito_types::param_expr::{MetaTy, ParamContext, ParamExpr, ParamId, ParamRef};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{FuncTy, ParamDecl, Ty, TyArg, TyKind};
use pliron::context::Context;

use super::*;
use crate::kgen::param::import_param;
use crate::types::{import_ty_args, import_type};

fn context() -> Context {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    ctx
}

fn imported(ctx: &Context, argument: &TyArg) -> PayloadTyArg {
    import_ty_args(ctx, std::slice::from_ref(argument))
        .expect("the dialects hold the argument")
        .remove(0)
}

fn read(name: &str, meta: MetaTy) -> ParamExpr {
    ParamContext::shared().decl_ref(ParamId::new("S", 0), name, meta)
}

fn parameter(name: &str) -> Ty {
    TyKind::Param {
        binder: ParamRef {
            id: ParamId::new("S", 1),
            name: name.into(),
        },
        bounds: Vec::new(),
        callable_bound: None,
        trait_param: None,
    }
    .into()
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

/// Each argument the readers are compared over, closed and open.
fn arguments() -> Vec<TyArg> {
    let mask = |lanes: &[bool]| CtValue::Simd {
        dtype: Dtype::Bool,
        lanes: lanes.iter().map(|lane| CtLane::Bool(*lane)).collect(),
    };
    let closed = [
        CtValue::Int(4),
        CtValue::Bool(true),
        mask(&[true]),
        CtValue::Str("s".into()),
        CtValue::KgenString("s".into()),
        CtValue::Trait(vec!["Writable".into()]),
        CtValue::Type(Ty::int()),
        CtValue::RemovedArg,
        CtValue::Tuple(vec![CtValue::Int(1), CtValue::Bool(false)]),
        CtValue::Tuple(vec![CtValue::Type(Ty::int()), CtValue::Type(Ty::bool())]),
        CtValue::Tuple(vec![CtValue::Str("s".into()), CtValue::Int(1)]),
        CtValue::List(vec![CtValue::Str("s".into())]),
        CtValue::Struct {
            name: SymbolRef::new("P"),
            fields: vec![("x".into(), CtValue::Str("s".into()))],
        },
        CtValue::Pointer {
            memory: Some(vec![None, Some(CtValue::Str("s".into()))]),
            offset: 0,
        },
        CtValue::FuncSymbol(FuncSymbolRef::bare("f")),
        CtValue::FuncSymbol(applied_symbol()),
    ];
    let shared = ParamContext::shared();
    let list = |meta| MetaTy::ParamList(Box::new(meta));
    let open = [
        read("n", MetaTy::value(Ty::int())),
        read("b", MetaTy::value(Ty::bool())),
        read("s", MetaTy::value(TyKind::KgenString.into())),
        read(
            "t",
            MetaTy::value(TyKind::AnyTrait(vec!["AnyType".into()]).into()),
        ),
        read("f", MetaTy::value(thin_function())),
        read("g", MetaTy::value(generic_function())),
        read("Ts", list(MetaTy::Type)),
        read("vs", list(MetaTy::value(Ty::int()))),
        shared.type_shape(parameter("T")),
        shared.type_list(vec![Ty::int(), parameter("T")]),
        shared.value_list(&[
            read("n", MetaTy::value(Ty::int())),
            shared.type_shape(Ty::int()),
        ]),
        shared.unsolved(MetaTy::value(Ty::bool())),
    ];
    (closed.into_iter().map(TyArg::value))
        .chain(open.into_iter().map(TyArg::expr))
        .chain([
            TyArg::Ty(Ty::int()),
            TyArg::Ty(parameter("T")),
            TyArg::origin(Origin::Param(OriginParamId(3))),
        ])
        .collect()
}

/// A generic function's type, a generator that yields a function.
fn generic_function() -> Ty {
    let param = ParamDecl::Type {
        id: ParamId::new("g", 0),
        name: "U".to_string(),
        bounds: Vec::new(),
        trait_param: None,
        callable_bound: None,
        default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    };
    Ty::generator(vec![param], thin_function())
}

/// `f[T]`, a placeholder while `T` is open.
fn applied_symbol() -> FuncSymbolRef {
    FuncSymbolRef {
        symbol: SymbolRef::new("f"),
        arguments: vec![TyArg::Ty(parameter("T"))],
    }
}

/// Each reader answers `true` for the arguments `TyArg`'s does,
/// and for no other: a one-lane mask is no `Bool`, and a generic function's
/// type is a generator but no compile-time datum.
#[test]
fn an_argument_answers_as_the_check_s_does() {
    let ctx = &context();
    let readers: [(
        &str,
        fn(&TyArg) -> bool,
        fn(&PayloadTyArg, &Context) -> bool,
    ); 9] = [
        (
            "list",
            TyArg::is_parameter_list,
            PayloadTyArg::is_parameter_list,
        ),
        (
            "trait",
            TyArg::is_trait_valued,
            PayloadTyArg::is_trait_valued,
        ),
        (
            "metatype",
            TyArg::is_metatype_valued,
            PayloadTyArg::is_metatype_valued,
        ),
        (
            "time",
            TyArg::is_compile_time_only,
            PayloadTyArg::is_compile_time_only,
        ),
        (
            "attribute",
            TyArg::is_parameter_attribute,
            PayloadTyArg::is_parameter_attribute,
        ),
        ("symbolic", TyArg::is_symbolic, PayloadTyArg::is_symbolic),
        (
            "bool",
            |old| old.as_bool().is_some(),
            |new, ctx| new.as_bool(ctx).is_some(),
        ),
        (
            "bound",
            |old| old.value_expr().is_some() && !old.is_removed(),
            |new, ctx| new.bound_value(ctx).is_some(),
        ),
        (
            "binder",
            |old| old.as_decl_ref().is_some(),
            |new, ctx| new.as_binder(ctx).is_some(),
        ),
    ];
    let arguments = arguments();
    for (name, old, new) in readers {
        let (mut held, mut refused) = (0, 0);
        for argument in &arguments {
            let answer = old(argument);
            assert_eq!(
                new(&imported(ctx, argument), ctx),
                answer,
                "{name}: {argument}"
            );
            *if answer { &mut held } else { &mut refused } += 1;
        }
        assert!(held > 0 && refused > 0, "{name}: {held} and {refused}");
    }
}

#[test]
fn a_list_s_elements_are_arguments() {
    let ctx = &context();
    let mut lists = 0;
    for argument in arguments() {
        let held = imported(ctx, &argument);
        let types = (argument.type_list_elements()).map(|types| {
            types
                .iter()
                .map(|ty| import_type(ctx, ty).unwrap())
                .collect::<Vec<_>>()
        });
        assert_eq!(held.type_list_elements(ctx), types, "{argument}");
        let values = argument.value_list_elements();
        lists += usize::from(values.is_some());
        let elements = values
            .as_ref()
            .map(|values| import_ty_args(ctx, values).unwrap());
        assert_eq!(held.value_list_elements(ctx), elements, "{argument}");
        if let (Some(values), Some(elements)) = (values, elements) {
            let list = TyArg::value_list(values).map(|list| imported(ctx, &list));
            assert_eq!(PayloadTyArg::value_list(ctx, &elements), list, "{argument}");
        }
    }
    assert!(lists > 2, "{lists}");
}

/// A type read out of a list of a trait's types is typed by the trait, and
/// bound as a plain type.
#[test]
fn a_type_is_bound_as_a_plain_type() {
    let ctx = &context();
    let of_trait = MetaTy::Trait(TyKind::Trait(vec!["Writable".into()]).into());
    let typed = ParamContext::shared().type_shape_as(parameter("T"), &of_trait);
    let key = import_param(ctx, &typed).unwrap().0;
    let bound = PayloadTyArg::value(ctx, key);
    assert_ne!(bound, PayloadTyArg::Val(key));
    assert_eq!(bound, imported(ctx, &TyArg::expr(typed)));
    let read = import_param(ctx, &read("n", MetaTy::value(Ty::int())))
        .unwrap()
        .0;
    assert_eq!(PayloadTyArg::value(ctx, read), PayloadTyArg::Val(read));
}

#[test]
fn a_built_argument_is_the_imported_one() {
    let ctx = &context();
    let traits = vec!["Writable".to_string()];
    assert_eq!(
        PayloadTyArg::pack_trait(ctx, traits.clone()),
        imported(ctx, &TyArg::pack_trait(traits.clone())),
    );
    assert_ne!(
        PayloadTyArg::pack_trait(ctx, traits.clone()),
        PayloadTyArg::trait_value(ctx, traits, vec!["Copyable".to_string()]),
    );
    let symbol = CtValue::FuncSymbol(applied_symbol());
    let value = crate::kgen::param::value::import_value(ctx, &symbol).unwrap();
    let placed = PayloadTyArg::constant(ctx, value).unwrap();
    assert_eq!(placed, imported(ctx, &TyArg::value(symbol)));
    assert_eq!(placed.bound_value(ctx), None);
}

/// A type held at a trait it conforms to is one argument with the type itself.
#[test]
fn a_value_argument_holds_a_type_at_the_type_of_types() {
    let ctx = &context();
    let bound = TraitType::get(ctx, vec!["Copyable".to_string()]).into();
    for ty in [Ty::int(), parameter("T")] {
        let ty = import_type(ctx, &ty).expect("imports");
        let held = type_value::type_shape(ctx, ty, bound);
        assert_ne!(PayloadTyArg::Val(held), PayloadTyArg::type_value(ctx, ty));
        assert_eq!(
            PayloadTyArg::Val(argument_key(ctx, held)),
            PayloadTyArg::type_value(ctx, ty),
        );
    }

    let key = import_param(ctx, &read("n", MetaTy::int()))
        .expect("imports")
        .0;
    assert_eq!(argument_key(ctx, key), key);
}
