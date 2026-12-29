use mojito_ast::ast::Dtype;
use mojito_symbol::symbol::{self, InstanceArg, TypeKey};
use mojito_symbol::type_key::TyForm;
use mojito_types::ct::CtValue;
use mojito_types::origin::{Mutability, Origin, OriginParamId, RefTy};
use mojito_types::param_expr::{MetaTy, ParamContext, ParamExpr, ParamId, ParamRef};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    AddressSpaceSlot, FuncTy, GenericFuncTy, OriginKind, ParamDecl, SimdDtype, SimdWidth, Ty,
    TyArg, TyKind, kgen_simd_ty, simd_length_ty, simd_ty_from_slots,
};

use super::*;
use crate::types::{import_ty_args, import_type};

fn context() -> Context {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    ctx
}

fn applied(name: &str, args: Vec<TyArg>) -> Ty {
    TyKind::Struct(SymbolRef::new(name), args).into()
}

/// `def(tys…) thin`, a collector of each of `variadic` and `keywords`.
fn takes(tys: Vec<Ty>, variadic: Option<Ty>, keywords: Option<Ty>) -> FuncTy {
    let count = tys.len();
    FuncTy {
        environment: mojito_types::origin::CallableEnvironment::Thin,
        params: tys,
        names: (0..count).map(|index| format!("x{index}")).collect(),
        ret: Ty::none(),
        required: vec![true; count],
        variadic,
        variadic_convention: None,
        kw_variadic: keywords,
        positional_only: None,
        keyword_only: None,
        raises: false,
        error: None,
        conventions: vec![None; count],
        returns_reference: false,
        implicit_origins: 0,
        defaults: None,
    }
}

fn function(func: FuncTy) -> Ty {
    TyKind::Func(Box::new(func)).into()
}

/// Each name `ty` takes a part in is the one its `Ty` takes there: its member
/// table's, its instance's, that of the instance a struct over it is, and the
/// `__call__` of a function over it.
fn assert_types(ctx: &Context, tys: impl IntoIterator<Item = Ty>) {
    for ty in tys {
        let import = |ty: &Ty| {
            import_type(ctx, ty).unwrap_or_else(|error| panic!("imports `{ty}`: {error}"))
        };
        let handle = import(&ty);
        assert_eq!(
            member_table_name(ctx, handle),
            symbol::member_table_name(&ty).map(std::borrow::Cow::into_owned),
            "the member table of `{ty}`"
        );
        let holder = applied("Holder", vec![TyArg::Ty(ty.clone())]);
        for argument in [ty.clone(), holder] {
            assert_eq!(
                instance_symbol(ctx, "W", &[PayloadTyArg::Ty(import(&argument))]),
                symbol::instance_symbol("W", &[InstanceArg::Ty(argument.clone())]),
                "the instance at `{argument}`"
            );
        }
        let over = [
            takes(vec![ty.clone(), Ty::int()], None, None),
            takes(vec![Ty::int()], Some(ty.clone()), None),
            takes(Vec::new(), None, Some(ty.clone())),
        ];
        for called in over.into_iter().map(function).chain([ty]) {
            let handle = import(&called);
            assert_eq!(
                contract_target(ctx, handle),
                symbol::callable_contract_target(&called),
                "the call of `{called}`"
            );
            assert_eq!(
                requirement_target(ctx, handle),
                symbol::callable_requirement_target(&called),
                "the requirement of `{called}`"
            );
        }
    }
}

/// Each parameter names an instance as its `ParamExpr` does, alone and inside
/// a struct and an associated type.
fn assert_parameters(ctx: &Context, exprs: impl IntoIterator<Item = ParamExpr>) {
    for expr in exprs {
        let argument = import_ty_args(ctx, &[TyArg::expr(expr.clone())])
            .unwrap_or_else(|error| panic!("imports `{expr}`: {error}"));
        assert_eq!(
            instance_symbol(ctx, "W", &argument),
            symbol::instance_symbol("W", &[InstanceArg::Value(expr.clone())]),
            "the instance at `{expr}`"
        );
        let args = vec![TyArg::Ty(Ty::int()), TyArg::expr(expr)];
        let member = TyKind::Assoc {
            base: Ty::int(),
            name: "Element".into(),
            args: args.clone(),
        };
        assert_types(ctx, [applied("Buf", args), member.into()]);
    }
}

#[test]
fn every_type_is_named_as_the_check_names_it() {
    let params = ParamContext::shared();
    let ctx = context();
    assert_types(&ctx, crate::types::tests::samples(&params));
    assert_types(&ctx, crate::kgen::func::tests::samples(&params));
}

#[test]
fn every_parameter_is_named_as_the_check_names_it() {
    let params = ParamContext::shared();
    let ctx = context();
    let samples = crate::kgen::param::tests::samples(&params);
    assert_parameters(&ctx, samples.iter().cloned());
    let held = |value: &CtValue| params.constant(CtValue::Tuple(vec![value.clone()])).ok();
    let nested = samples.iter().filter_map(ParamExpr::as_constant);
    assert_parameters(&ctx, nested.filter_map(held));
}

#[test]
fn a_vector_an_address_and_a_text_are_named_as_the_check_names_them() {
    let params = ParamContext::shared();
    let ctx = context();
    let width = params.decl_ref(ParamId::new("f", 0), "w", MetaTy::value(simd_length_ty()));
    let space = params.decl_ref(
        ParamId::new("f", 1),
        "a",
        MetaTy::value(mojito_types::types::address_space_ty()),
    );
    let mut tys = vec![
        applied(LangItem::String.linked(), Vec::new()),
        applied("W$mono$TInt", vec![TyArg::Ty(Ty::int())]),
        applied("A-B", vec![TyArg::Ty(Ty::int())]),
        Ty::string_literal_of("a\nb"),
        Ty::string_literal_of("(a) b"),
        TyKind::KgenAddressSimd {
            width: SimdWidth::Known(1),
        }
        .into(),
    ];
    for dtype in [Dtype::Int, Dtype::Bool, Dtype::Float32, Dtype::UInt] {
        tys.push(kgen_simd_ty(dtype, 1));
        for width in [
            SimdWidth::Known(1),
            SimdWidth::Known(4),
            SimdWidth::Expr(width.clone()),
        ] {
            tys.push(simd_ty_from_slots(SimdDtype::Known(dtype), width).expect("a vector"));
        }
    }
    let deciding = ParamRef {
        id: ParamId::new("f", 2),
        name: "m".into(),
    };
    for mutability in [
        Mutability::Mutable,
        Mutability::Immutable,
        Mutability::param(deciding),
    ] {
        for space in [
            AddressSpaceSlot::Known(0),
            AddressSpaceSlot::Known(3),
            AddressSpaceSlot::Expr(space.clone()),
        ] {
            let origin = Origin::Param(OriginParamId(4));
            let reference = RefTy {
                referent: Ty::string_literal_of("x"),
                origin: origin.clone(),
                mutability: mutability.clone(),
                address_space: space.clone(),
            };
            tys.push(TyKind::Ref(reference).into());
            tys.push(Ty::pointer(Ty::int(), origin, &mutability, space));
        }
    }
    assert_types(&ctx, tys);
}

/// A method's parameter of its struct's own type is `Self` whatever origin a
/// struct names, but a pointer at another origin is no `Self`, so
/// `Pointer.__eq__`'s two overloads are two symbols.
#[test]
fn a_parameter_of_the_enclosing_type_is_named_as_the_check_names_it() {
    let ctx = context();
    let origin = |slot| Origin::Param(OriginParamId(slot));
    let pointer = |slot, mutability: &Mutability| {
        Ty::pointer(
            Ty::int(),
            origin(slot),
            mutability,
            AddressSpaceSlot::Known(0),
        )
    };
    let view = |slot, mutable: bool| {
        applied(
            "View",
            vec![
                TyArg::Val(ParamContext::shared().boolean(mutable)),
                TyArg::Origin(origin(slot), OriginKind::Origin),
            ],
        )
    };
    let deciding = |slot| {
        Mutability::param(ParamRef {
            id: ParamId::new("f", slot),
            name: "m".into(),
        })
    };
    let cases = [
        (pointer(1, &deciding(0)), pointer(1, &deciding(0)), true),
        (pointer(1, &deciding(0)), pointer(2, &deciding(3)), false),
        (pointer(1, &deciding(0)), pointer(2, &deciding(0)), false),
        (view(1, false), view(2, false), true),
        (view(1, false), view(2, true), false),
    ];
    for (receiver, ty, is_self) in cases {
        let import = |ty: &Ty| import_type(&ctx, ty).expect("imports");
        let key = TypeKey::of(&HandleForm(&ctx), &import(&ty), Some(&import(&receiver)));
        assert_eq!(
            key.as_str(),
            TypeKey::of(&TyForm, &ty, Some(&receiver)).as_str(),
            "`{ty}` in `{receiver}`"
        );
        assert_eq!(key.as_str() == "Self", is_self, "`{ty}` in `{receiver}`");
    }
}

/// A generic contract's requirement is spelled over its parameters' slots: a
/// type, a pack and the elements of its list, a value, and one bounded by a
/// callable over those before it.
#[test]
fn a_generic_contract_is_named_over_its_slots() {
    let ctx = context();
    let params = ParamContext::shared();
    let id = |slot| ParamId::new("f", slot);
    let decl = |slot, name: &str, callable_bound, variadic| ParamDecl::Type {
        id: id(slot),
        name: name.to_string(),
        bounds: vec!["Copyable".to_string()],
        trait_param: None,
        callable_bound,
        default: None,
        infer_only: false,
        keyword_only: false,
        variadic,
        constraints: Vec::new(),
    };
    let read = |slot, name: &str, callable_bound| -> Ty {
        TyKind::Param {
            binder: ParamRef {
                id: id(slot),
                name: name.into(),
            },
            bounds: vec!["Copyable".to_string()],
            callable_bound,
            trait_param: None,
        }
        .into()
    };
    let element = read(0, "T", None);
    let visitor = function(takes(vec![element.clone()], None, None));
    let bounded = read(2, "F", Some(visitor.clone()));
    let pack = read(3, "*Ts", None);
    let count = params.decl_ref(id(1), "n", MetaTy::int());
    let decls = vec![
        decl(0, "T", None, false),
        ParamDecl::Value {
            id: id(1),
            name: "n".to_string(),
            ty: Ty::int(),
            default: None,
            callable_default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        },
        decl(2, "F", Some(visitor), false),
        decl(3, "*Ts", None, true),
    ];
    let sized = applied("Array", vec![TyArg::Ty(element), TyArg::expr(count)]);
    let elements = TyKind::VariadicPack(pack.clone()).into();
    for func in [
        takes(vec![sized.clone(), bounded.clone()], None, None),
        takes(vec![sized], Some(pack), None),
        takes(vec![elements], None, Some(bounded)),
    ] {
        let decls = decls.clone();
        let generic = Ty::func_generator(GenericFuncTy { decls, func });
        assert_types(
            &ctx,
            [read(9, "G", Some(generic.clone().into())), generic.into()],
        );
    }
}

/// A function's inflated struct is one for each signature: whichever
/// declaration owns and spells the signature's own binders, but apart for each
/// enclosing binder it names and each error it types.
#[test]
fn an_inflated_function_is_named_by_its_signature() {
    let ctx = context();
    let read = |owner: &str, slot, name: &str| -> Ty {
        TyKind::Param {
            binder: ParamRef {
                id: ParamId::new(owner, slot),
                name: name.into(),
            },
            bounds: vec!["Copyable".to_string()],
            callable_bound: None,
            trait_param: None,
        }
        .into()
    };
    let generic = |owner: &str, name: &str| -> Ty {
        let decls = vec![ParamDecl::Type {
            id: ParamId::new(owner, 0),
            name: name.to_string(),
            bounds: vec!["Copyable".to_string()],
            trait_param: None,
            callable_bound: None,
            default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        }];
        let func = takes(vec![read(owner, 0, name)], None, None);
        Ty::func_generator(GenericFuncTy { decls, func }).into()
    };
    let raising = |error: Option<Ty>| {
        function(FuncTy {
            raises: true,
            error,
            ..takes(vec![Ty::int()], None, None)
        })
    };
    let over = |tys: &[Ty]| function(takes(tys.to_vec(), None, None));
    let name = |ty: &Ty| inflated_function_name(&ctx, import_type(&ctx, ty).expect("imports"));
    assert_eq!(name(&generic("f", "T")), name(&generic("g", "U")));
    let two_owners = [read("Holder", 0, "T"), read("Holder.map", 1, "U")];
    let apart = [
        over(&[Ty::int()]),
        generic("f", "T"),
        over(&two_owners),
        over(&[two_owners[0].clone(), read("Holder.fold", 1, "U")]),
        over(&[read("Other", 0, "T"), two_owners[1].clone()]),
        raising(None),
        raising(Some(applied("Failure", Vec::new()))),
        raising(Some(applied("Timeout", Vec::new()))),
    ];
    let names: std::collections::BTreeSet<String> = apart.iter().map(name).collect();
    assert_eq!(names.len(), apart.len());
}
