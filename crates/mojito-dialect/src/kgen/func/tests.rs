use mojito_ast::ast::ArgConvention;
use mojito_common::token::SourceSpan;
use mojito_types::ct::{CtValue, FuncSymbolRef};
use mojito_types::origin::{
    CallableEnvironment, CaptureOrigin, CaptureOriginSet, ElementIndex, InteriorTag, Mutability,
    Origin, OriginParamId, OriginPlace, OriginSeg, OwnerId, RefTy,
};
use mojito_types::param_expr::{MetaTy, ParamContext, ParamId, ParamRef};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    AddressSpaceSlot, CallableDefault, ConstraintOperand, FuncTy, GeneratorTy, GenericConstraint,
    GenericFuncTy, OriginMutability, PackPredicateRef, ParamDecl, TrivialLifecycle, Ty, TyArg,
    TyKind,
};
use pliron::context::Context;
use pliron::parsable::{Parsable, parse_from_str};
use pliron::printable::Printable;
use pliron::r#type::TypeHandle;

use crate::kgen::param::domain::spelled_type;
use crate::kgen::param::generator::signature_of;
use crate::kgen::types::FuncType;
use crate::kgen::utils::function;
use crate::lit::type_decl_info::is_parametric_function;
use crate::types::{import_type, isa};

pub fn samples(params: &ParamContext) -> Vec<Ty> {
    let bare = |mutate: fn(&mut FuncTy)| -> Ty {
        let mut func = func(3);
        mutate(&mut func);
        TyKind::Func(Box::new(func)).into()
    };
    let generic: Ty = Ty::func_generator(GenericFuncTy {
        decls: decls(params),
        func: full_func(params),
    });
    vec![
        TyKind::Func(Box::new(full_func(params))).into(),
        TyKind::Func(Box::new(func(0))).into(),
        bare(|func| func.environment = CallableEnvironment::Default),
        bare(|func| func.raises = true),
        bare(|func| func.required = vec![true, false, false]),
        declaring("f", Vec::new()),
        declaring("g", Vec::new()),
        declaring("g", vec![TyArg::Ty(Ty::int())]),
        declaring("g", vec![TyArg::Ty(Ty::bool())]),
        bare(|func| func.variadic = Some(Ty::int())),
        bare(|func| {
            func.variadic = Some(Ty::int());
            func.variadic_convention = Some(ArgConvention::Var);
        }),
        bare(|func| func.kw_variadic = Some(Ty::int())),
        bare(|func| func.keyword_only = Some(0)),
        bare(|func| {
            func.keyword_only = Some(1);
            func.variadic = Some(Ty::int());
        }),
        bare(|func| func.positional_only = Some(3)),
        bare(|func| {
            func.positional_only = Some(1);
            func.keyword_only = Some(1);
        }),
        generic.clone(),
        Ty::func_generator(GenericFuncTy {
            decls: decls(params)[3..6].to_vec(),
            func: func(1),
        }),
        TyKind::Generator(Box::new(GeneratorTy {
            params: decls(params),
            body: TyKind::Struct(SymbolRef::new("S"), Vec::new()).into(),
        }))
        .into(),
        TyKind::Generator(Box::new(GeneratorTy {
            params: decls(params)[..1].to_vec(),
            body: generic,
        }))
        .into(),
    ]
}

/// A function type whose two defaults the function `symbol` declares.
fn declaring(symbol: &str, arguments: Vec<TyArg>) -> Ty {
    TyKind::Func(Box::new(FuncTy {
        required: vec![true, false, false],
        defaults: Some(Box::new(FuncSymbolRef {
            symbol: SymbolRef::new(symbol),
            arguments,
        })),
        ..func(3)
    }))
    .into()
}

fn context() -> Context {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    ctx
}

fn binder(owner: &str, slot: usize, name: &str) -> ParamRef {
    ParamRef {
        id: ParamId::new(owner, slot),
        name: name.into(),
    }
}

fn func(params: usize) -> FuncTy {
    FuncTy {
        environment: CallableEnvironment::Thin,
        params: vec![Ty::int(); params],
        names: (0..params).map(|index| format!("a{index}")).collect(),
        ret: Ty::int(),
        required: vec![true; params],
        variadic: None,
        variadic_convention: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        raises: false,
        error: None,
        conventions: vec![None; params],
        returns_reference: false,
        implicit_origins: 0,
        defaults: None,
    }
}

fn place(root: u32, path: Vec<OriginSeg>) -> Origin {
    Origin::Place(OriginPlace {
        root: OwnerId(root),
        path,
    })
}

/// Every origin form a reference type names, one over the `n` that [`decls`]
/// declares.
fn named_origins(params: &ParamContext) -> Vec<Origin> {
    let i = params.decl_ref(ParamId::new("g", 1), "n", MetaTy::int());
    let implicit = |index| Origin::Implicit { depth: 0, index };
    vec![
        implicit(0),
        implicit(1),
        Origin::Param(OriginParamId(0)),
        Origin::Static,
        Origin::Untracked { mutable: true },
        Origin::UnsafeAny { mutable: false },
        Origin::Projected(
            Box::new(implicit(0)),
            vec![
                OriginSeg::Field("x".to_string()),
                OriginSeg::AnyIndex,
                OriginSeg::Element(ElementIndex::Known(2)),
                OriginSeg::Element(ElementIndex::Expr(i)),
                OriginSeg::Interior(InteriorTag::Known("e".to_string())),
                OriginSeg::Subtree,
            ],
        ),
        Origin::SelfParam,
    ]
}

/// A signature setting every field: each convention, both markers with
/// both collectors, a typed `raises`, two implicit origins, and `ref`
/// types, the result's over every origin form.
fn full_func(params: &ParamContext) -> FuncTy {
    let conventions = [
        None,
        Some(ArgConvention::Imm),
        Some(ArgConvention::Mut),
        Some(ArgConvention::Ref),
        Some(ArgConvention::Var),
        Some(ArgConvention::Deinit),
        Some(ArgConvention::Out),
    ];
    let count = conventions.len();
    let mut types = vec![Ty::int(); count];
    types[1] = Ty::lit_ref(RefTy::implicit(Ty::int(), 0, Mutability::Immutable));
    types[2] = Ty::lit_ref(RefTy {
        address_space: AddressSpaceSlot::Known(3),
        ..RefTy::implicit(Ty::int(), 1, Mutability::Mutable)
    });
    types[3] = Ty::lit_ref(RefTy {
        referent: Ty::int(),
        origin: Origin::Param(OriginParamId(0)),
        mutability: Mutability::param(binder("g", 9, "m")),
        address_space: AddressSpaceSlot::GENERIC,
    });
    FuncTy {
        environment: CallableEnvironment::Capturing(CaptureOriginSet(vec![
            CaptureOrigin::read(Origin::Static),
            CaptureOrigin::write(place(2, vec![OriginSeg::Field("f".to_string())])),
        ])),
        params: types,
        required: (0..count).map(|index| index % 2 == 0).collect(),
        variadic: Some(Ty::bool()),
        kw_variadic: Some(Ty::int()),
        positional_only: Some(2),
        keyword_only: Some(5),
        raises: true,
        error: Some(Ty::error()),
        conventions: conventions.to_vec(),
        ret: Ty::lit_ref(RefTy {
            referent: Ty::int(),
            origin: Origin::union(named_origins(params)),
            mutability: Mutability::Mutable,
            address_space: AddressSpaceSlot::GENERIC,
        }),
        returns_reference: true,
        implicit_origins: 2,
        ..func(count)
    }
}

/// Every declaration kind with every field set, constraints on two
/// declarations, and every constraint and callable default form. The last
/// four are plain ones the others name.
fn decls(params: &ParamContext) -> Vec<ParamDecl> {
    let n = params.decl_ref(ParamId::new("g", 1), "n", MetaTy::int());
    let flag = params.decl_ref(ParamId::new("g", 7), "flag", MetaTy::bool());
    let pack = ConstraintOperand::Param(binder("g", 0, "T"));
    let operand = |value| ConstraintOperand::Value(CtValue::Int(value));
    let symbol = CallableDefault::Symbol(FuncSymbolRef {
        symbol: SymbolRef::new("twice"),
        arguments: vec![TyArg::Ty(Ty::int())],
    });
    let plain = |slot, name: &str, ty| ParamDecl::Value {
        id: ParamId::new("g", slot),
        name: name.to_string(),
        ty,
        default: None,
        callable_default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    };
    let traits = vec!["Copyable".to_string(), "Movable".to_string()];
    vec![
        ParamDecl::Type {
            id: ParamId::new("g", 0),
            name: "T".to_string(),
            bounds: vec!["Copyable".to_string(), "Movable".to_string()],
            trait_param: Some(binder("g", 6, "Tr")),
            callable_bound: Some(TyKind::Func(Box::new(func(1))).into()),
            default: Some(Ty::int()),
            infer_only: false,
            keyword_only: true,
            variadic: true,
            constraints: vec![
                GenericConstraint::WithMessage(
                    Box::new(GenericConstraint::Conforms {
                        operand: ConstraintOperand::Values(Box::new(pack.clone())),
                        trait_name: "Copyable".to_string(),
                    }),
                    "copy it".to_string(),
                ),
                GenericConstraint::Located(
                    Box::new(GenericConstraint::Bool(true)),
                    SourceSpan::new(Some("m.mojo".to_string()), (4, 9)),
                ),
                GenericConstraint::PackPredicate {
                    operand: pack.clone(),
                    predicate: PackPredicateRef::Trivial(TrivialLifecycle::Movable),
                    all: true,
                },
                GenericConstraint::PackContains {
                    operand: pack.clone(),
                    element: ConstraintOperand::Type(Ty::int()),
                },
                GenericConstraint::Trivial(TrivialLifecycle::Copyable, pack.clone()),
            ],
        },
        ParamDecl::Value {
            id: ParamId::new("g", 1),
            name: "n".to_string(),
            ty: Ty::int(),
            default: Some(n.clone()),
            callable_default: None,
            infer_only: true,
            keyword_only: false,
            variadic: true,
            constraints: vec![
                GenericConstraint::Eq(
                    ConstraintOperand::PackLength(Box::new(pack)),
                    ConstraintOperand::Expr(n),
                ),
                GenericConstraint::And(
                    Box::new(GenericConstraint::Ne(operand(1), operand(2))),
                    Box::new(GenericConstraint::Or(
                        Box::new(GenericConstraint::Lt(operand(1), operand(2))),
                        Box::new(GenericConstraint::Not(Box::new(GenericConstraint::Bool(
                            false,
                        )))),
                    )),
                ),
                GenericConstraint::Le(operand(1), operand(2)),
                GenericConstraint::Gt(operand(1), operand(2)),
                GenericConstraint::Ge(operand(1), operand(2)),
            ],
        },
        ParamDecl::Value {
            id: ParamId::new("g", 2),
            name: "f".to_string(),
            ty: TyKind::Func(Box::new(func(0))).into(),
            default: None,
            callable_default: Some(CallableDefault::If {
                condition: flag,
                then_value: Box::new(symbol),
                else_value: Box::new(CallableDefault::Parameter(binder("g", 8, "h"))),
            }),
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        },
        ParamDecl::Origin {
            id: ParamId::new("g", 3),
            name: "o".to_string(),
            origin: OriginParamId(3),
            mutability: OriginMutability::Binder(binder("g", 9, "m")),
            infer_only: true,
            keyword_only: false,
            lit: true,
            mlir_origin: Some(OriginParamId(5)),
        },
        ParamDecl::Origin {
            id: ParamId::new("g", 4),
            name: "p".to_string(),
            origin: OriginParamId(4),
            mutability: OriginMutability::Fixed(true),
            infer_only: false,
            keyword_only: true,
            lit: false,
            mlir_origin: None,
        },
        ParamDecl::Origin {
            id: ParamId::new("g", 5),
            name: "s".to_string(),
            origin: OriginParamId(5),
            mutability: OriginMutability::Set,
            infer_only: false,
            keyword_only: false,
            lit: false,
            mlir_origin: None,
        },
        plain(6, "Tr", TyKind::AnyTrait(traits).into()),
        plain(7, "flag", Ty::bool()),
        plain(8, "h", TyKind::Func(Box::new(func(0))).into()),
        plain(9, "m", Ty::bool()),
    ]
}

/// Each sample imports to one handle, and prints to a text that parses, in a
/// fresh context, to the handle the sample imports to there.
#[test]
fn callable_types_round_trip_through_print_and_parse() {
    let params = ParamContext::shared();
    let source = context();
    for ty in samples(&params) {
        let handle = import_type(&source, &ty).unwrap_or_else(|error| panic!("`{ty}`: {error}"));
        assert_eq!(import_type(&source, &ty).expect("imports again"), handle);
        let text = handle.disp(&source).to_string();
        let mut target = context();
        let parsed = parse_from_str(TypeHandle::parser(()), &mut target, &text)
            .unwrap_or_else(|error| panic!("`{text}` does not parse: {error}"));
        assert_eq!(parsed.disp(&target).to_string(), text);
        assert_eq!(import_type(&target, &ty).expect("re-imports"), parsed);
        assert_eq!(spelled_type(&target, parsed), ty.to_string(), "{text}");
    }
}

/// A generic function over origin binders alone stays a runtime function.
#[test]
fn an_origin_only_generic_function_stays_a_runtime_function() {
    let params = ParamContext::shared();
    let ctx = context();
    let ty: Ty = Ty::func_generator(GenericFuncTy {
        decls: decls(&params)[3..6].to_vec(),
        func: func(1),
    });
    let handle = import_type(&ctx, &ty).expect("imports");
    assert!(function(&ctx, handle).is_some() && !is_parametric_function(&ctx, handle));
}

/// A generator that yields a function and a generic function are two types, the
/// first over a generator of no parameters.
#[test]
fn a_generator_over_a_function_type_is_no_generic_function() {
    let params = ParamContext::shared();
    let ctx = context();
    let decls = decls(&params);
    let ty: Ty = TyKind::Func(Box::new(func(1))).into();
    let yields = import_type(&ctx, &Ty::generator(decls.clone(), ty.clone())).expect("imports");
    let body = signature_of(&ctx, yields).expect("a generator").body;
    let inner = signature_of(&ctx, body).expect("a generator of no parameters");
    assert!(inner.decls.is_empty() && isa::<FuncType>(&ctx, inner.body));
    assert_eq!(inner.body, import_type(&ctx, &ty).expect("imports"));
    assert!(function(&ctx, yields).is_none());

    let generic = import_type(
        &ctx,
        &Ty::func_generator(GenericFuncTy {
            decls,
            func: func(1),
        }),
    )
    .expect("imports");
    assert_ne!(yields, generic);
    assert!(function(&ctx, generic).is_some());
}

/// Each shape the type does not keep is refused by name.
#[test]
fn shapes_the_type_does_not_keep_are_refused() {
    let ctx = context();
    let refused = |ty: Ty| assert!(import_type(&ctx, &ty).is_err(), "`{ty}` imported");
    let with = |mutate: fn(&mut FuncTy)| -> Ty {
        let mut func = func(2);
        mutate(&mut func);
        TyKind::Func(Box::new(func)).into()
    };
    refused(with(|func| {
        func.names.pop();
    }));
    refused(with(|func| func.positional_only = Some(0)));
    refused(with(|func| func.returns_reference = true));
    refused(with(|func| func.conventions[0] = Some(ArgConvention::Ref)));
    refused(with(|func| func.positional_only = Some(3)));
    refused(with(|func| func.keyword_only = Some(2)));
    refused(with(|func| {
        func.positional_only = Some(2);
        func.keyword_only = Some(1);
    }));
    refused(with(|func| {
        func.variadic_convention = Some(ArgConvention::Var);
    }));
    refused(with(|func| func.error = Some(Ty::error())));
    let decl = |mutate: fn(&mut ParamDecl)| -> Ty {
        let mut decls = decls(&ParamContext::shared());
        mutate(&mut decls[1]);
        Ty::func_generator(GenericFuncTy {
            decls,
            func: func(0),
        })
    };
    refused(decl(|decl| {
        if let ParamDecl::Value { keyword_only, .. } = decl {
            *keyword_only = true;
        }
    }));
    refused(decl(|decl| {
        if let ParamDecl::Value {
            callable_default, ..
        } = decl
        {
            *callable_default = Some(CallableDefault::Parameter(binder("g", 0, "h")));
        }
    }));
}

/// A rewrite reaches each type of a signature, a declared default's among them,
/// and leaves what its environment captures.
#[test]
fn a_signature_is_rewritten_as_the_check_rewrites_it() {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    let params = ParamContext::shared();
    let mut func = full_func(&params);
    func.defaults = Some(Box::new(FuncSymbolRef {
        symbol: SymbolRef::new("f"),
        arguments: vec![TyArg::Ty(Ty::int()), TyArg::value(CtValue::Int(3))],
    }));
    let (int, bool) = (Ty::int(), Ty::bool());
    let rewritten = func.map_types(|ty| if *ty == int { bool.clone() } else { ty.clone() });
    let import = |func: &FuncTy| {
        import_type(&ctx, &TyKind::Func(Box::new(func.clone())).into()).expect("imports")
    };
    let [from, to] = [&int, &bool].map(|ty| import_type(&ctx, ty).expect("imports"));
    let made = function(&ctx, import(&func))
        .expect("a function")
        .try_map_types(&ctx, |ty| {
            Ok::<_, std::convert::Infallible>(if ty == from { to } else { ty })
        });
    assert_eq!(made, Ok(import(&rewritten)));
}
