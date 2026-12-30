//! Which of the samples each conversion rule over two types takes for which.

use super::*;
use mojito_ast::ast::ArgConvention;
use mojito_dialect::display::source;
use mojito_dialect::kgen::func::FuncSignature;
use mojito_dialect::lit::origin::untracked;
use mojito_dialect::lit::signature::PayloadEnvironment;
use mojito_dialect::lit::types::{OriginSetType, OriginType};

use super::samples::Sample;

/// Assert that the pairs of `types` for which `rule` answers yes are those
/// `expected` records: a line for each type, the positions of the types it
/// answers yes with after the type.
fn assert_pairs(
    ctx: &Context,
    expected: &ExpectFile,
    types: &[Sample],
    rule: fn(AstType, &Context, AstType) -> bool,
) {
    let mut text = String::new();
    for (at, from) in types.iter().enumerate() {
        let answers = samples::positions(types.iter().map(|to| rule(from.ty, ctx, to.ty)));
        writeln!(text, "{at} {} ={answers}", from.spelling).expect("writes");
    }
    expected.assert_eq(&text);
}

fn symbolic_mutability(ctx: &Context) -> OriginMutSlot {
    OriginMutSlot::of_binder(ctx, &PayloadBinder::from_ref(&binder("f", 5, "m")))
}

/// Every origin in each place a conversion reads one: a struct's argument, a
/// pointer's, a reference's, and a pack of references'.
fn held_origins(ctx: &mut Context) -> Vec<Sample> {
    let origins = samples::origins(ctx);
    let ctx = &*ctx;
    let int = AstType::int(ctx);
    let applications = origins.iter().flat_map(|origin| {
        let kinds = [
            (
                "Holder",
                OriginType::get(ctx, OriginMutSlot::Known(false)).into(),
            ),
            ("Setter", OriginSetType::get(ctx).into()),
        ];
        kinds.map(|(name, ty)| Sample {
            ty: applied(
                ctx,
                name,
                vec![PayloadTyArg::Origin {
                    origin: *origin,
                    ty,
                }],
            ),
            spelling: format!("{name} {}", source(ctx, *origin)),
        })
    });
    let references = origins.iter().flat_map(|origin| {
        let mutabilities = [
            ("immutable", OriginMutSlot::Known(false)),
            ("mutable", OriginMutSlot::Known(true)),
            ("m", symbolic_mutability(ctx)),
        ];
        mutabilities.into_iter().flat_map(move |(name, slot)| {
            let held = referent(ctx, *origin, slot);
            let pointer = AstType::pointer_over(ctx, &held).expect("a `Pointer`");
            let pack = AstType::reference_pack(ctx, vec![int], held.origin.clone());
            [
                ("pointer", pointer),
                ("reference", reference(ctx, &held)),
                ("pack", pack),
            ]
            .map(|(form, ty)| Sample {
                ty,
                spelling: format!("{form} {} {name}", source(ctx, *origin)),
            })
        })
    });
    applications.chain(references).collect()
}

#[test]
fn a_type_coerces_to_the_types_that_take_it() {
    let mut ctx = registered_context();
    let functions = samples::functions(&mut ctx);
    // A type argument keeps the argument list a conversion of a value drops.
    let arguments: Vec<Sample> = (functions.iter())
        .map(|func| Sample {
            ty: over(&ctx, "Box", &[func.ty]),
            spelling: format!("Box[{}]", func.spelling),
        })
        .collect();
    let types: Vec<Sample> = (samples::types(&mut ctx).into_iter())
        .chain(samples::shapes(&mut ctx))
        .chain(samples::generators(&mut ctx))
        .chain(samples::generics(&mut ctx))
        .chain(functions)
        .chain(arguments)
        .collect();
    let expected = expect_file!["conversions/types.txt"];
    assert_pairs(&ctx, &expected, &types, |from, ctx, to| {
        from.coerces(ctx, to)
    });
}

#[test]
fn an_origin_converts_to_the_origins_that_hold_it() {
    let mut ctx = registered_context();
    let types = held_origins(&mut ctx);
    let expected = expect_file!["conversions/origins.txt"];
    assert_pairs(&ctx, &expected, &types, |from, ctx, to| {
        from.coerces(ctx, to)
    });
}

#[test]
fn a_generator_converts_to_one_that_binds_as_it_does() {
    let mut ctx = registered_context();
    let types: Vec<Sample> = (samples::generators(&mut ctx).into_iter())
        .chain(samples::generics(&mut ctx))
        .chain([samples::int(&ctx)])
        .collect();
    let expected = expect_file!["conversions/generators.txt"];
    assert_pairs(&ctx, &expected, &types, |from, ctx, to| {
        from.generator_converts(ctx, to)
    });
}

/// A function serves a contract that raises, or that lets an argument it only
/// reads be written, and no contract that promises less than it asks.
#[test]
fn a_function_fulfills_a_contract_one_way() {
    let ctx = &registered_context();
    let (int, bool, error) = (AstType::int(ctx), AstType::bool(ctx), AstType::error(ctx));
    let one = |error| signature(ctx, &[int], error);
    let of = |signature: FuncSignature| function(ctx, signature);
    let shown = |ty: AstType| ty.display(PrinterContext::new(ctx)).to_string();
    let plain = of(one(None));
    let stricter = [
        (plain, of(one(Some(error)))),
        (of(one(Some(int))), of(one(Some(error)))),
        (
            passing(ctx, ArgConvention::Imm),
            passing(ctx, ArgConvention::Mut),
        ),
        (capturing(ctx, PayloadEnvironment::Thin), plain),
    ];
    for (function, contract) in stricter {
        let (named, asked) = (shown(function), shown(contract));
        assert!(
            function.callable_bound_accepts(ctx, contract),
            "{named} at {asked}"
        );
        assert!(
            !contract.callable_bound_accepts(ctx, function),
            "{asked} at {named}"
        );
    }
    let mut renamed = one(None);
    renamed.arguments[0].name = "other".to_string();
    let renamed = of(renamed);
    assert!(renamed.callable_bound_accepts(ctx, plain));
    assert!(plain.callable_bound_accepts(ctx, renamed));
    for other in [
        of(signature(ctx, &[bool], None)),
        of(signature(ctx, &[int, bool], None)),
        of(FuncSignature {
            result: int.0,
            ..one(None)
        }),
        of(FuncSignature {
            variadic: Some((int.0, PayloadConvention::Unspelled)),
            ..one(None)
        }),
        passing(ctx, ArgConvention::Var),
        int,
    ] {
        assert!(
            !other.callable_bound_accepts(ctx, plain),
            "{}",
            shown(other)
        );
        assert!(
            !plain.callable_bound_accepts(ctx, other),
            "{}",
            shown(other)
        );
    }
}

/// A generic function's parameters are told apart by position, and each of its
/// `where` clauses is one the contract states.
#[test]
fn a_generic_function_fulfills_a_contract_over_its_parameters() {
    let mut ctx = registered_context();
    let generics: Vec<AstType> = (samples::generics(&mut ctx).iter())
        .map(|sample| sample.ty)
        .collect();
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
    let fulfills =
        |function: &AstType, contract: &AstType| function.callable_bound_accepts(&ctx, *contract);
    assert!(fulfills(spelled, renamed) && fulfills(renamed, spelled));
    assert!(fulfills(spelled, constrained) && !fulfills(constrained, spelled));
    assert!(fulfills(located, over_constrained) && !fulfills(over_constrained, located));
    let plain = function(&ctx, signature(&ctx, &[AstType::int(&ctx)], None));
    assert!(!fulfills(spelled, &plain));
}

/// Two contracts are one where each converts to the other over one list of
/// parameters, whose `where` clauses are part of it.
#[test]
fn a_contract_is_one_over_a_list_of_parameters() {
    let mut ctx = registered_context();
    let types: Vec<Sample> = (samples::functions(&mut ctx).into_iter())
        .chain(samples::generics(&mut ctx))
        .chain([samples::int(&ctx)])
        .collect();
    let expected = expect_file!["conversions/contracts.txt"];
    assert_pairs(&ctx, &expected, &types, |left, ctx, right| {
        left.is_same_contract(ctx, right)
    });
}

#[test]
fn a_generic_function_is_told_by_its_parameters_and_their_clauses() {
    let mut ctx = registered_context();
    let types = samples::generics(&mut ctx);
    let ctx = &ctx;
    let same =
        |left: usize, right: usize| types[left].ty.same_generic_callable(ctx, types[right].ty);
    let last = types.len() - 1;
    assert!(same(0, 1), "one signature two declarations own and spell");
    assert!(
        same(last - 1, last),
        "one contract over another's parameter"
    );
    assert!(!same(0, 3), "a `where` clause is part of the signature");
    assert!(!same(0, 6), "so is each parameter");
    let int = AstType::int(ctx);
    assert!(!int.same_generic_callable(ctx, int));
    let plain = function(ctx, signature(ctx, &[int], None));
    let mut text = String::new();
    for ty in types.iter().map(|sample| sample.ty).chain([int, plain]) {
        let canonical = ty.canonical_generic_callable(ctx);
        let shown = canonical.display(PrinterContext::new(ctx));
        writeln!(text, "{shown}: {}", canonical.0.disp(ctx)).expect("writes");
    }
    expect_file!["conversions/canonical.txt"].assert_eq(&text);
}

#[test]
fn storage_takes_no_more_than_it_can_track() {
    let mut ctx = registered_context();
    let [one, two, ..] = samples::origins(&mut ctx)[..] else {
        panic!("the samples are fewer than the cases");
    };
    let ctx = &ctx;
    let (read, write) = (OriginMutSlot::Known(false), OriginMutSlot::Known(true));
    let reference =
        |origin, slot: &OriginMutSlot| reference(ctx, &referent(ctx, origin, slot.clone()));
    let pointer = |origin, slot: &OriginMutSlot| {
        AstType::pointer_over(ctx, &referent(ctx, origin, slot.clone())).expect("a `Pointer`")
    };
    let takes = |to: AstType, from: AstType| from.storage_coerces(ctx, to);
    let untracked = untracked(ctx, false);
    let binder = samples::origin(ctx, &samples::binder("f", 3, "o"));

    let tracked = reference(one, &write);
    assert!(takes(reference(two, &read), tracked));
    assert!(!takes(reference(untracked, &read), tracked));
    assert!(takes(
        reference(untracked, &read),
        reference(untracked, &read)
    ));
    assert!(!takes(tracked, reference(one, &read)));

    let (shared, exclusive) = (pointer(one, &read), pointer(one, &write));
    assert!(takes(pointer(binder, &write), exclusive));
    assert!(!takes(pointer(binder, &write), shared));
    assert!(takes(pointer(binder, &symbolic_mutability(ctx)), shared));
    let held = |pointer| {
        let pair = AstType::tuple_of(ctx, vec![pointer, AstType::bool(ctx)]);
        AstType::list_of(ctx, pair)
    };
    assert!(takes(held(pointer(binder, &write)), held(exclusive)));
    assert!(!takes(held(pointer(binder, &write)), held(shared)));

    let closure = capturing(ctx, PayloadEnvironment::Capturing(Vec::new()));
    let plain = capturing(ctx, PayloadEnvironment::Default);
    assert!(takes(closure, closure));
    assert!(!takes(plain, closure));
}
