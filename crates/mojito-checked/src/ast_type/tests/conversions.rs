//! Each conversion rule over two handles answers as `Ty`'s does over the types,
//! on every pair of its samples.

use super::*;
use mojito_ast::ast::ArgConvention;
use mojito_common::token::SourceSpan;
use mojito_types::origin::{
    CaptureAccess, CaptureOrigin, CaptureOriginSet, ElementIndex, OriginParamId, OriginPlace,
    OriginSeg, OwnerId,
};
use mojito_types::types::{ConstraintOperand, GenericConstraint, LitOriginMut};

/// Assert that `of_handle` answers as `of_ty` over each pair of `types`, which
/// give each answer for two types that are not one.
fn assert_pairs(
    rule: &str,
    types: &[Ty],
    of_ty: fn(&Ty, &Ty) -> bool,
    of_handle: fn(AstType, &Context, AstType) -> bool,
) {
    let ctx = registered_context();
    let held: Vec<(&Ty, AstType)> = types.iter().map(|ty| (ty, handle(&ctx, ty))).collect();
    let mut answers = [false; 2];
    for (from, from_handle) in &held {
        for (to, to_handle) in &held {
            let expected = of_ty(from, to);
            answers[usize::from(expected)] |= from != to;
            assert_eq!(
                of_handle(*from_handle, &ctx, *to_handle),
                expected,
                "{rule}: `{from:?}` and `{to:?}`"
            );
        }
    }
    assert_eq!(answers, [true; 2], "`{rule}` has a pair for each answer");
}

fn raising(error: Option<Ty>) -> FuncTy {
    FuncTy {
        raises: true,
        ..func(vec![Ty::int()], error)
    }
}

fn place(root: u32, path: &[OriginSeg]) -> Origin {
    Origin::Place(OriginPlace {
        root: OwnerId(root),
        path: path.to_vec(),
    })
}

fn symbolic_mutability() -> Mutability {
    Mutability::param(ParamRef {
        id: id("f", 5),
        name: "m".into(),
    })
}

/// An origin of each form, projections, casts, and unions among them.
fn origins() -> Vec<Origin> {
    let field = |name: &str| OriginSeg::Field(name.into());
    let element = OriginSeg::Element(ElementIndex::Known(0));
    let binder = Origin::Param(OriginParamId(0));
    let below = |segment| Origin::Projected(Box::new(binder.clone()), vec![segment]);
    vec![
        place(1, &[]),
        place(2, &[]),
        place(1, &[field("a")]),
        place(1, &[field("a"), field("b")]),
        place(1, &[element.clone()]),
        place(1, &[field("a"), element.clone()]),
        place(1, &[OriginSeg::AnyIndex]),
        place(1, &[OriginSeg::Interior("element".into())]),
        place(1, &[OriginSeg::Subtree]),
        place(1, &[field("a"), OriginSeg::Subtree]),
        binder.clone(),
        Origin::Of(OriginParamId(0)),
        Origin::SelfParam,
        below(element),
        below(OriginSeg::Subtree),
        Origin::Static,
        Origin::Untracked { mutable: false },
        Origin::Untracked { mutable: true },
        Origin::UnsafeAny { mutable: false },
        Origin::UnsafeAny { mutable: true },
        Origin::Unbound,
        Origin::immutable(place(1, &[])),
        Origin::immutable(place(1, &[field("a")])),
        Origin::mut_cast(Origin::Static, LitOriginMut::Known(true)),
        Origin::mut_cast(binder.clone(), LitOriginMut::Known(true)),
        Origin::mut_cast(Origin::Of(OriginParamId(0)), LitOriginMut::Known(true)),
        Origin::mut_cast(
            binder.clone(),
            LitOriginMut::Expr(symbolic_mutability().mut_argument()),
        ),
        Origin::union([place(1, &[]), place(2, &[])]),
        Origin::union([place(1, &[]), place(2, &[]), place(3, &[])]),
        Origin::union([place(1, &[]), Origin::Static]),
        Origin::union([place(1, &[]), binder]),
        Origin::union([place(1, &[]), Origin::Of(OriginParamId(0))]),
        Origin::immutable(Origin::union([place(1, &[]), place(2, &[])])),
        Origin::Union(Vec::new()),
    ]
}

/// Function types that differ in one part each.
fn functions() -> Vec<FuncTy> {
    let one = || func(vec![Ty::int()], None);
    let two = || func(vec![Ty::int(), Ty::bool()], None);
    let captured = |root, access| CaptureOrigin {
        origin: place(root, &[]),
        access,
    };
    let capturing = |captures| CallableEnvironment::Capturing(CaptureOriginSet(captures));
    let over = |index, mutability| Ty::lit_ref(RefTy::implicit(Ty::int(), index, mutability));
    let source = |symbol: &str| {
        Some(Box::new(FuncSymbolRef {
            symbol: SymbolRef::new(symbol),
            arguments: vec![TyArg::Ty(parameter(0, "T", None))],
        }))
    };
    let mut functions = vec![
        one(),
        two(),
        func(vec![Ty::bool()], None),
        func(vec![Ty::int_literal_of(&IntLiteral::from(7))], None),
        FuncTy {
            names: vec!["other".to_string()],
            ..one()
        },
        FuncTy {
            ret: Ty::int(),
            ..one()
        },
        FuncTy {
            ret: Ty::int_literal_of(&IntLiteral::from(7)),
            ..one()
        },
        FuncTy {
            required: vec![false],
            ..one()
        },
        FuncTy {
            required: vec![false],
            defaults: source("use"),
            ..one()
        },
        FuncTy {
            required: vec![false],
            defaults: source("times"),
            ..one()
        },
        FuncTy {
            positional_only: Some(1),
            ..two()
        },
        FuncTy {
            keyword_only: Some(1),
            ..two()
        },
        FuncTy {
            variadic: Some(Ty::int()),
            ..one()
        },
        FuncTy {
            variadic: Some(Ty::int()),
            variadic_convention: Some(ArgConvention::Imm),
            ..one()
        },
        FuncTy {
            variadic: Some(Ty::int()),
            variadic_convention: Some(ArgConvention::Var),
            ..one()
        },
        FuncTy {
            variadic: Some(Ty::bool()),
            ..two()
        },
        FuncTy {
            variadic: Some(Ty::bool()),
            keyword_only: Some(1),
            ..two()
        },
        FuncTy {
            kw_variadic: Some(Ty::int()),
            ..one()
        },
        FuncTy {
            kw_variadic: Some(Ty::bool()),
            ..one()
        },
        raising(None),
        raising(Some(Ty::error())),
        raising(Some(Ty::int())),
        raising(Some(TyKind::Never.into())),
        FuncTy {
            conventions: vec![Some(ArgConvention::Ref)],
            implicit_origins: 1,
            ..func(vec![over(0, Mutability::Mutable)], None)
        },
        FuncTy {
            conventions: vec![Some(ArgConvention::Ref)],
            implicit_origins: 1,
            ..func(vec![over(0, Mutability::Immutable)], None)
        },
        FuncTy {
            conventions: vec![Some(ArgConvention::Ref)],
            ret: over(0, Mutability::Mutable),
            returns_reference: true,
            implicit_origins: 1,
            ..func(vec![over(0, Mutability::Mutable)], None)
        },
        // One contract at two counts of the implicit origins before it.
        FuncTy {
            conventions: vec![None, Some(ArgConvention::Ref)],
            ret: over(0, Mutability::Mutable),
            returns_reference: true,
            implicit_origins: 1,
            ..func(vec![Ty::int(), over(0, Mutability::Mutable)], None)
        },
        FuncTy {
            conventions: vec![None, Some(ArgConvention::Ref)],
            ret: over(1, Mutability::Mutable),
            returns_reference: true,
            implicit_origins: 2,
            ..func(
                vec![over(0, Mutability::Immutable), over(1, Mutability::Mutable)],
                None,
            )
        },
    ];
    functions.extend(
        [
            ArgConvention::Imm,
            ArgConvention::Mut,
            ArgConvention::Var,
            ArgConvention::Deinit,
        ]
        .map(|convention| FuncTy {
            conventions: vec![Some(convention)],
            ..one()
        }),
    );
    functions.extend(
        [
            CallableEnvironment::Thin,
            capturing(Vec::new()),
            capturing(vec![captured(1, CaptureAccess::Read)]),
            capturing(vec![captured(1, CaptureAccess::Write)]),
            capturing(vec![
                captured(1, CaptureAccess::Read),
                captured(2, CaptureAccess::Write),
            ]),
        ]
        .map(|environment| FuncTy {
            environment,
            ..one()
        }),
    );
    functions
}

pub(super) fn type_decl(owner: &str, slot: usize, name: &str) -> ParamDecl {
    ParamDecl::Type {
        id: id(owner, slot),
        name: name.to_string(),
        bounds: vec!["Copyable".to_string()],
        trait_param: None,
        callable_bound: None,
        default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    }
}

pub(super) fn value_decl(owner: &str, slot: usize, name: &str, ty: Ty) -> ParamDecl {
    ParamDecl::Value {
        id: id(owner, slot),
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

/// The type parameter `owner` declares at `slot`.
pub(super) fn declared(owner: &str, slot: usize, name: &str) -> Ty {
    TyKind::Param {
        binder: ParamRef {
            id: id(owner, slot),
            name: name.into(),
        },
        bounds: vec!["Copyable".to_string()],
        callable_bound: None,
        trait_param: None,
    }
    .into()
}

fn constrained(mut decl: ParamDecl, constraints: Vec<GenericConstraint>) -> ParamDecl {
    *decl.constraints_mut().expect("a type or a value") = constraints;
    decl
}

/// Generic functions over parameters of one owner or another, spelled,
/// defaulted, and constrained one way or another.
fn generic_functions() -> Vec<Ty> {
    let conforms = |owner: &str| GenericConstraint::Conforms {
        operand: ConstraintOperand::Param(ParamRef {
            id: id(owner, 0),
            name: "T".into(),
        }),
        trait_name: "Movable".to_string(),
    };
    let generic = |decls, func| Ty::func_generator(GenericFuncTy { decls, func });
    let over = |owner: &str, name: &str| func(vec![declared(owner, 0, name)], None);
    let nested = |owner: &str| {
        let contract = generic(
            vec![type_decl("inner", 0, "U")],
            func(
                vec![declared(owner, 0, "T"), declared("inner", 0, "U")],
                None,
            ),
        );
        generic(vec![type_decl(owner, 0, "T")], func(vec![contract], None))
    };
    let mut inferred = type_decl("f", 0, "T");
    if let ParamDecl::Type {
        infer_only,
        default,
        ..
    } = &mut inferred
    {
        (*infer_only, *default) = (true, Some(Ty::int()));
    }
    let mut bounded = type_decl("f", 1, "F");
    if let ParamDecl::Type { callable_bound, .. } = &mut bounded {
        *callable_bound = Some(TyKind::Func(Box::new(over("f", "T"))).into());
    }
    let message = |owner: &str| {
        let condition = Box::new(conforms(owner));
        GenericConstraint::WithMessage(condition, "why".to_string())
    };
    let located = |owner: &str| {
        let location = SourceSpan {
            source: Some("one.mojo".to_string()),
            span: (1, 4),
            syntax: None,
        };
        GenericConstraint::Located(Box::new(message(owner)), location)
    };
    vec![
        generic(vec![type_decl("f", 0, "T")], over("f", "T")),
        generic(vec![type_decl("g", 0, "U")], over("g", "U")),
        generic(vec![inferred], over("f", "T")),
        generic(
            vec![constrained(type_decl("f", 0, "T"), vec![conforms("f")])],
            over("f", "T"),
        ),
        generic(
            vec![constrained(type_decl("g", 0, "T"), vec![located("g")])],
            over("g", "T"),
        ),
        generic(
            vec![constrained(
                type_decl("g", 0, "T"),
                vec![located("g"), GenericConstraint::Bool(true)],
            )],
            over("g", "T"),
        ),
        generic(
            vec![type_decl("f", 0, "T"), value_decl("f", 1, "n", Ty::int())],
            over("f", "T"),
        ),
        generic(
            vec![
                type_decl("g", 0, "T"),
                value_decl("g", 1, "n", declared("g", 0, "T")),
            ],
            over("g", "T"),
        ),
        generic(vec![type_decl("f", 0, "T"), bounded], over("f", "T")),
        generic(
            vec![type_decl("f", 0, "T")],
            FuncTy {
                conventions: vec![Some(ArgConvention::Mut)],
                ..over("f", "T")
            },
        ),
        nested("f"),
        nested("g"),
    ]
}

/// Generators of a value: of a type, of a literal, and of a function.
fn generators() -> Vec<Ty> {
    let mut inferred = type_decl("f", 0, "T");
    if let ParamDecl::Type { infer_only, .. } = &mut inferred {
        *infer_only = true;
    }
    let literal = Ty::int_literal_of(&IntLiteral::from(7));
    let list = |owner: &str, name: &str| types::list_type(declared(owner, 0, name));
    vec![
        Ty::generator(Vec::new(), Ty::int()),
        Ty::generator(vec![type_decl("f", 0, "T")], list("f", "T")),
        Ty::generator(vec![type_decl("g", 0, "U")], list("g", "U")),
        Ty::generator(vec![inferred], list("f", "T")),
        Ty::generator(vec![type_decl("f", 0, "T")], Ty::int()),
        Ty::generator(vec![type_decl("f", 0, "T")], literal),
        Ty::generator(
            vec![
                type_decl("g", 0, "T"),
                value_decl("g", 1, "x", declared("g", 0, "T")),
            ],
            Ty::int(),
        ),
        Ty::generator(
            vec![type_decl("f", 0, "T")],
            function(vec![declared("f", 0, "T")]),
        ),
        Ty::generator(
            vec![type_decl("g", 0, "T")],
            TyKind::Func(Box::new(FuncTy {
                raises: true,
                ..func(vec![declared("g", 0, "T")], None)
            }))
            .into(),
        ),
        Ty::generator(vec![value_decl("f", 0, "n", Ty::int())], Ty::int()),
    ]
}

/// Vectors, associated types, and aggregates whose parts convert or do not.
fn shapes() -> Vec<Ty> {
    let hole = types::simd_ty_from_slots(
        SimdDtype::Known(Dtype::Float32),
        SimdWidth::inferred(&ParamContext::shared()),
    );
    let literal = Ty::int_literal_of(&IntLiteral::from(7));
    let associated = |origin: Origin, base: Ty| {
        TyKind::Assoc {
            base,
            name: "Iter".to_string(),
            args: vec![TyArg::Origin(origin, OriginKind::Origin)],
        }
        .into()
    };
    let field = OriginSeg::Field("a".into());
    let mut shapes = vec![
        hole.expect("a vector"),
        vector(SimdDtype::Known(Dtype::Float32), 1),
        vector(SimdDtype::Known(Dtype::Bool), 4),
        vector(SimdDtype::Known(Dtype::Int), 4),
        associated(place(1, &[]), Ty::int()),
        associated(place(1, std::slice::from_ref(&field)), Ty::int()),
        associated(place(1, &[]), Ty::bool()),
    ];
    for element in [
        Ty::int(),
        Ty::bool(),
        literal,
        pointer(place(1, &[])),
        pointer(place(1, &[field])),
    ] {
        shapes.extend([
            types::list_type(element.clone()),
            TyKind::ComptimeList(element.clone()).into(),
            TyKind::Tuple(vec![element.clone()]).into(),
            TyKind::Tuple(vec![element.clone(), Ty::bool()]).into(),
            TyKind::Variant(vec![element.clone(), Ty::bool()]).into(),
            Ty::kgen_pointer(element, AddressSpaceSlot::GENERIC),
        ]);
    }
    shapes
}

/// Every origin in each place a conversion reads one: a struct's argument, a
/// pointer's, a reference's, and a pack of references'.
fn held_origins() -> Vec<Ty> {
    let held = |origin: &Origin| {
        [
            applied(
                "Holder",
                vec![TyArg::Origin(origin.clone(), OriginKind::Origin)],
            ),
            applied(
                "Setter",
                vec![TyArg::Origin(origin.clone(), OriginKind::Set)],
            ),
        ]
    };
    let referring = |origin: &Origin, mutability: &Mutability| -> [Ty; 3] {
        [
            Ty::pointer(
                Ty::int(),
                origin.clone(),
                mutability,
                AddressSpaceSlot::GENERIC,
            ),
            Ty::lit_ref(RefTy {
                referent: Ty::int(),
                origin: origin.clone(),
                mutability: mutability.clone(),
                address_space: AddressSpaceSlot::GENERIC,
            }),
            TyKind::LitRefPack {
                elements: vec![Ty::int()],
                origin: origin.clone(),
                mutability: mutability.clone(),
            }
            .into(),
        ]
    };
    let mutabilities = [
        Mutability::Immutable,
        Mutability::Mutable,
        symbolic_mutability(),
    ];
    let origins = origins();
    let applications = origins.iter().flat_map(held);
    let references = origins.iter().flat_map(|origin| {
        mutabilities
            .iter()
            .flat_map(|mutability| referring(origin, mutability))
    });
    applications.chain(references).collect()
}

fn as_types(functions: Vec<FuncTy>) -> impl Iterator<Item = Ty> {
    functions
        .into_iter()
        .map(|func| TyKind::Func(Box::new(func)).into())
}

#[test]
fn a_type_coerces_as_the_check_has_it() {
    let mut types = samples();
    types.extend(shapes());
    types.extend(generators());
    types.extend(generic_functions());
    types.extend(as_types(functions()));
    // A type argument keeps the argument list a conversion of a value drops.
    let arguments: Vec<Ty> = as_types(functions())
        .map(|func| applied("Box", vec![TyArg::Ty(func)]))
        .collect();
    types.extend(arguments);
    assert_pairs("coerces", &types, types::coerces, |from, ctx, to| {
        from.coerces(ctx, to)
    });
}

#[test]
fn an_origin_converts_as_the_check_has_it() {
    assert_pairs(
        "coerces",
        &held_origins(),
        types::coerces,
        |from, ctx, to| from.coerces(ctx, to),
    );
}

#[test]
fn a_generator_converts_as_the_check_has_it() {
    let mut types = generators();
    types.extend(generic_functions());
    types.push(Ty::int());
    assert_pairs(
        "generator_converts",
        &types,
        types::generator_converts,
        |from, ctx, to| from.generator_converts(ctx, to),
    );
}

/// A function serves a contract that raises, or that lets an argument it only
/// reads be written, and no contract that promises less than it asks.
#[test]
fn a_function_fulfills_a_contract_one_way() {
    let ctx = registered_context();
    let fulfills = |function: &Ty, contract: &Ty| {
        handle(&ctx, function).callable_bound_accepts(&ctx, handle(&ctx, contract))
    };
    let of = |func: FuncTy| Ty::func(func);
    let one = || func(vec![Ty::int()], None);
    let passed = |convention| {
        of(FuncTy {
            conventions: vec![Some(convention)],
            ..one()
        })
    };
    let environment = |environment| {
        of(FuncTy {
            environment,
            ..one()
        })
    };
    let stricter = [
        (of(one()), of(raising(Some(Ty::error())))),
        (of(raising(Some(Ty::int()))), of(raising(Some(Ty::error())))),
        (passed(ArgConvention::Imm), passed(ArgConvention::Mut)),
        (
            environment(CallableEnvironment::Thin),
            environment(CallableEnvironment::Default),
        ),
    ];
    for (function, contract) in &stricter {
        assert!(fulfills(function, contract), "{function} at {contract}");
        assert!(!fulfills(contract, function), "{contract} at {function}");
    }
    let plain = of(one());
    let renamed = of(FuncTy {
        names: vec!["other".to_string()],
        ..one()
    });
    assert!(fulfills(&renamed, &plain) && fulfills(&plain, &renamed));
    for other in [
        of(func(vec![Ty::bool()], None)),
        of(func(vec![Ty::int(), Ty::bool()], None)),
        of(FuncTy {
            ret: Ty::int(),
            ..one()
        }),
        of(FuncTy {
            variadic: Some(Ty::int()),
            ..one()
        }),
        passed(ArgConvention::Var),
        Ty::int(),
    ] {
        assert!(!fulfills(&other, &plain), "{other} at {plain}");
        assert!(!fulfills(&plain, &other), "{plain} at {other}");
    }
}

/// A generic function's parameters are told apart by position, and each of its
/// `where` clauses is one the contract states.
#[test]
fn a_generic_function_fulfills_a_contract_over_its_parameters() {
    let ctx = registered_context();
    let generics = generic_functions();
    let [
        spelled,
        renamed,
        _,
        constrained,
        located,
        over_constrained,
        ..,
    ] = generics.as_slice()
    else {
        panic!("the samples are fewer than the cases");
    };
    let fulfills = |function: &Ty, contract: &Ty| {
        handle(&ctx, function).callable_bound_accepts(&ctx, handle(&ctx, contract))
    };
    assert!(fulfills(spelled, renamed) && fulfills(renamed, spelled));
    assert!(fulfills(spelled, constrained) && !fulfills(constrained, spelled));
    assert!(fulfills(located, over_constrained) && !fulfills(over_constrained, located));
    assert!(!fulfills(spelled, &Ty::func(func(vec![Ty::int()], None))));
}

/// Two contracts are one where each converts to the other over one list of
/// parameters, whose `where` clauses are part of it.
#[test]
fn a_contract_is_one_over_a_list_of_parameters() {
    let mut types: Vec<Ty> = as_types(functions()).collect();
    types.extend(generic_functions());
    types.push(Ty::int());
    assert_pairs(
        "is_same_contract",
        &types,
        |left, right| {
            let converts =
                |left: &Ty, right: &Ty| types::coerces(left, right) && types::coerces(right, left);
            let erased = types::erase_generic_callable_binders;
            match (erased(left), erased(right)) {
                (Some((left_decls, left)), Some((right_decls, right))) => {
                    left_decls == right_decls && converts(&left, &right)
                }
                (None, None) => converts(left, right),
                _ => false,
            }
        },
        |left, ctx, right| left.is_same_contract(ctx, right),
    );
}

#[test]
fn a_generic_functions_identity_is_as_the_check_has_it() {
    let types = generic_functions();
    let ctx = registered_context();
    let same = |left: usize, right: usize| {
        handle(&ctx, &types[left]).same_generic_callable(&ctx, handle(&ctx, &types[right]))
    };
    let last = types.len() - 1;
    assert!(same(0, 1), "one signature two declarations own and spell");
    assert!(
        same(last - 1, last),
        "one contract over another's parameter"
    );
    assert!(!same(0, 3), "a `where` clause is part of the signature");
    assert!(!same(0, 6), "so is each parameter");
    let int = handle(&ctx, &Ty::int());
    assert!(!int.same_generic_callable(&ctx, int));
    for ty in types.iter().chain(&[Ty::int(), function(vec![Ty::int()])]) {
        let canonical = types::canonical_generic_callable(ty);
        let found = handle(&ctx, ty).canonical_generic_callable(&ctx);
        assert_eq!(
            found.display(PrinterContext::new(&ctx)).to_string(),
            canonical.to_string()
        );
        assert!(found.is_equal_canon(&ctx, handle(&ctx, &canonical)));
    }
}

#[test]
fn storage_takes_no_more_than_it_can_track() {
    let ctx = registered_context();
    let takes = |to: &Ty, from: &Ty| handle(&ctx, from).storage_coerces(&ctx, handle(&ctx, to));
    let reference = |origin: Origin, mutability: Mutability| {
        Ty::lit_ref(RefTy {
            referent: Ty::int(),
            origin,
            mutability,
            address_space: AddressSpaceSlot::GENERIC,
        })
    };
    let pointer = |origin: Origin, mutability: &Mutability| {
        Ty::pointer(Ty::int(), origin, mutability, AddressSpaceSlot::GENERIC)
    };
    let untracked = || Origin::Untracked { mutable: false };
    let binder = || Origin::Param(OriginParamId(3));
    let (read, write) = (Mutability::Immutable, Mutability::Mutable);

    let tracked = reference(place(1, &[]), write.clone());
    assert!(takes(&reference(place(2, &[]), read.clone()), &tracked));
    assert!(!takes(&reference(untracked(), read.clone()), &tracked));
    assert!(takes(
        &reference(untracked(), read.clone()),
        &reference(untracked(), read.clone())
    ));
    assert!(!takes(&tracked, &reference(place(1, &[]), read.clone())));

    let (shared, exclusive) = (
        pointer(place(1, &[]), &read),
        pointer(place(1, &[]), &write),
    );
    assert!(takes(&pointer(binder(), &write), &exclusive));
    assert!(!takes(&pointer(binder(), &write), &shared));
    assert!(takes(&pointer(binder(), &symbolic_mutability()), &shared));
    let held = |pointer: Ty| types::list_type(types::tuple_type(vec![pointer, Ty::bool()]));
    assert!(takes(&held(pointer(binder(), &write)), &held(exclusive)));
    assert!(!takes(&held(pointer(binder(), &write)), &held(shared)));

    let closure = |environment| {
        Ty::func(FuncTy {
            environment,
            ..func(vec![Ty::int()], None)
        })
    };
    let capturing = closure(CallableEnvironment::Capturing(CaptureOriginSet(Vec::new())));
    let plain = closure(CallableEnvironment::Default);
    assert!(takes(&capturing, &capturing));
    assert!(!takes(&plain, &capturing));
}
