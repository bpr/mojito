use mojito_ast::ast::ArgConvention;
use mojito_types::ct::{CtValue, FuncSymbolRef};
use mojito_types::origin::{
    CallableEnvironment, CaptureOrigin, CaptureOriginSet, ElementIndex, InteriorTag, Origin,
    OriginParamId, OriginPlace, OriginSeg, OwnerId, RefSig, SigMutability, SigOrigin,
};
use mojito_types::param_expr::{MetaTy, ParamContext, ParamId, ParamRef};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    AddressSpaceSlot, CallableDefault, ConstraintOperand, FuncTy, GeneratorTy, GenericConstraint,
    GenericFuncTy, OriginMutability, PackPredicateRef, ParamDecl, TransferEffect, TransferSet,
    TrivialLifecycle, Ty, TyArg, TyKind,
};
use pliron::context::Context;
use pliron::parsable::{Parsable, parse_from_str};
use pliron::printable::Printable;
use pliron::r#type::TypeHandle;

use crate::types::{ExportContext, export_type, import_type};

pub(crate) fn samples(params: &ParamContext) -> Vec<Ty> {
    let bare = |mutate: fn(&mut FuncTy)| -> Ty {
        let mut func = func(3);
        mutate(&mut func);
        TyKind::Func(Box::new(func)).into()
    };
    let generic: Ty = TyKind::GenericFunc(Box::new(GenericFuncTy {
        decls: decls(params),
        func: full_func(params),
    }))
    .into();
    vec![
        TyKind::Func(Box::new(full_func(params))).into(),
        TyKind::Func(Box::new(func(0))).into(),
        bare(|func| func.environment = CallableEnvironment::Default),
        bare(|func| func.raises = true),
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
        TyKind::GenericFunc(Box::new(GenericFuncTy {
            decls: decls(params)[3..6].to_vec(),
            func: func(1),
        }))
        .into(),
        TyKind::Generator(Box::new(GeneratorTy {
            params: decls(params),
            result: TyKind::Struct(SymbolRef::new("S"), Vec::new()).into(),
        }))
        .into(),
        TyKind::Generator(Box::new(GeneratorTy {
            params: decls(params)[..1].to_vec(),
            result: generic,
        }))
        .into(),
    ]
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
        ref_params: vec![None; params],
        ref_return: None,
        transfers: TransferSet::default(),
        defaults: None,
    }
}

fn place(root: u32, path: Vec<OriginSeg>) -> Origin {
    Origin::Place(OriginPlace {
        root: OwnerId(root),
        path,
    })
}

/// Every contract origin form, one over the `n` that [`decls`] declares.
fn sig_origins(params: &ParamContext) -> Vec<SigOrigin> {
    let i = params.register(ParamId::new("g", 1), "n", MetaTy::int());
    vec![
        SigOrigin::Self_,
        SigOrigin::Param(1),
        SigOrigin::Bound(Origin::Param(OriginParamId(0))),
        SigOrigin::Static,
        SigOrigin::Untracked { mutable: true },
        SigOrigin::UnsafeAny { mutable: false },
        SigOrigin::Projected(
            Box::new(SigOrigin::Param(0)),
            vec![
                OriginSeg::Field("x".to_string()),
                OriginSeg::AnyIndex,
                OriginSeg::Element(ElementIndex::Known(2)),
                OriginSeg::Element(ElementIndex::Expr(i)),
                OriginSeg::Element(ElementIndex::Binder(1)),
                OriginSeg::Interior(InteriorTag::Known("e".to_string())),
                OriginSeg::Interior(InteriorTag::Binder(0)),
                OriginSeg::Subtree,
            ],
        ),
        SigOrigin::Union(vec![SigOrigin::Param(0), SigOrigin::Self_]),
        SigOrigin::Infer,
        SigOrigin::Carried(Ty::int()),
    ]
}

/// A signature setting every field: each convention, both markers with
/// both collectors, a typed `raises`, `ref` contracts, and a transfer over
/// every contract origin form.
fn full_func(params: &ParamContext) -> FuncTy {
    let origins = sig_origins(params);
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
    let mut ref_params = vec![None; count];
    ref_params[3] = Some(RefSig {
        origin: SigOrigin::Bound(Origin::Param(OriginParamId(0))),
        mutability: SigMutability::BoolParam(1),
        address_space: AddressSpaceSlot::GENERIC,
    });
    ref_params[2] = Some(RefSig {
        origin: origins[6].clone(),
        mutability: SigMutability::Infer,
        address_space: AddressSpaceSlot::Known(3),
    });
    FuncTy {
        environment: CallableEnvironment::Capturing(CaptureOriginSet(vec![
            CaptureOrigin::read(Origin::Static),
            CaptureOrigin::write(place(2, vec![OriginSeg::Field("f".to_string())])),
        ])),
        required: (0..count).map(|index| index % 2 == 0).collect(),
        variadic: Some(Ty::bool()),
        kw_variadic: Some(Ty::int()),
        positional_only: Some(2),
        keyword_only: Some(5),
        raises: true,
        error: Some(Ty::error()),
        conventions: conventions.to_vec(),
        ref_params,
        ref_return: Some(Box::new(RefSig {
            origin: SigOrigin::Projected(Box::new(SigOrigin::Infer), Vec::new()),
            mutability: SigMutability::Mutable,
            address_space: AddressSpaceSlot::GENERIC,
        })),
        transfers: TransferSet(
            origins
                .into_iter()
                .map(|src| TransferEffect {
                    dest: SigOrigin::Self_,
                    src,
                    src_is_place: true,
                    mutable: false,
                })
                .collect(),
        ),
        ..func(count)
    }
}

/// Every declaration kind with every field set, constraints on two
/// declarations, and every constraint and callable default form. The last
/// four are plain ones the others name.
fn decls(params: &ParamContext) -> Vec<ParamDecl> {
    let n = params.register(ParamId::new("g", 1), "n", MetaTy::int());
    let flag = params.register(ParamId::new("g", 7), "flag", MetaTy::bool());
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

fn bytes(ty: &Ty) -> Option<Vec<u8>> {
    mojito_types::origin::encoding_packaged_owners(|| postcard::to_stdvec(ty)).ok()
}

/// Each sample imports, prints, parses back in a fresh context, and exports
/// to itself: equal, displayed and encoded the same, and re-imported to
/// the handle it parsed as.
#[test]
fn callable_types_round_trip_through_print_and_parse() {
    let params = ParamContext::new();
    let source = context();
    for ty in samples(&params) {
        let handle = import_type(&source, &ty).unwrap_or_else(|error| panic!("`{ty}`: {error}"));
        assert_eq!(import_type(&source, &ty).expect("imports again"), handle);
        let text = handle.disp(&source).to_string();
        let mut target = context();
        let parsed = parse_from_str(TypeHandle::parser(()), &mut target, &text)
            .unwrap_or_else(|error| panic!("`{text}` does not parse: {error}"));
        assert_eq!(parsed.disp(&target).to_string(), text);
        let exported = export_type(&target, &ExportContext::from(params.clone()), parsed)
            .unwrap_or_else(|error| panic!("`{text}` does not export: {error}"));
        assert_eq!(exported, ty, "{text}");
        assert_eq!(exported.to_string(), ty.to_string(), "{text}");
        assert_eq!(bytes(&exported), bytes(&ty), "{text}");
        assert_eq!(import_type(&target, &exported).expect("re-imports"), parsed);
    }
}

/// A generic function over origin binders alone stays a runtime function.
#[test]
fn an_origin_only_generic_function_stays_a_runtime_function() {
    let params = ParamContext::new();
    let ctx = context();
    let ty: Ty = TyKind::GenericFunc(Box::new(GenericFuncTy {
        decls: decls(&params)[3..6].to_vec(),
        func: func(1),
    }))
    .into();
    let handle = import_type(&ctx, &ty).expect("imports");
    assert!(
        export_type(&ctx, &ExportContext::from(params), handle)
            .expect("exports")
            .is_runtime_function()
    );
}

/// Two function types differing only in transfers, which `Ty` equality
/// leaves out, are two Pliron types.
#[test]
fn transfers_keep_types_apart() {
    let params = ParamContext::new();
    let ctx = context();
    let plain = func(1);
    let decorated = FuncTy {
        transfers: TransferSet(vec![TransferEffect {
            dest: SigOrigin::Self_,
            src: SigOrigin::Param(0),
            src_is_place: true,
            mutable: false,
        }]),
        ..func(1)
    };
    assert_eq!(plain, decorated);
    let [plain, decorated] = [plain, decorated]
        .map(|func| import_type(&ctx, &TyKind::Func(Box::new(func)).into()).expect("imports"));
    assert_ne!(plain, decorated);
    let transfers = |handle| match export_type(&ctx, &ExportContext::from(params.clone()), handle)
        .expect("exports")
        .kind()
    {
        TyKind::Func(func) => func.transfers.0.len(),
        _ => unreachable!("a function type"),
    };
    assert_eq!((transfers(plain), transfers(decorated)), (0, 1));
}

/// Each shape export would not give back is refused by name.
#[test]
fn shapes_export_would_not_give_back_are_refused() {
    let params = ParamContext::new();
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
        let mut decls = decls(&ParamContext::new());
        mutate(&mut decls[1]);
        TyKind::GenericFunc(Box::new(GenericFuncTy {
            decls,
            func: func(0),
        }))
        .into()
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
    refused(
        TyKind::Generator(Box::new(GeneratorTy {
            params: decls(&params),
            result: TyKind::Func(Box::new(func(0))).into(),
        }))
        .into(),
    );
    refused(TyKind::Overload(vec![TyKind::Func(Box::new(func(0))).into()]).into());
}
