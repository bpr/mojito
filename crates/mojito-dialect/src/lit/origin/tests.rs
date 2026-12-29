use super::*;
use mojito_types::origin::{OriginParamId, OriginPlace, RefTy};
use mojito_types::param_expr::{MetaTy, ParamContext, ParamExpr, ParamId, ParamRef};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind};
use pliron::parsable::{Parsable, parse_from_str};
use pliron::printable::Printable;

use crate::kgen::func::{FnEffects, FuncSignature};
use crate::kgen::param::domain::spelled_type;
use crate::lit::signature::{FnOriginMetadata, PayloadEnvironment};
use crate::types::import_type;

/// At least one origin of every form, each projection step and operand
/// kind included.
pub fn samples(params: &ParamContext) -> Vec<Origin> {
    let i = binder_expr(params, 0, "i", MetaTy::int());
    let name = binder_expr(params, 1, "name", MetaTy::value(TyKind::KgenString.into()));
    let mutable = binder_expr(params, 2, "m", MetaTy::bool());
    let o = Origin::Param(OriginParamId(0));
    vec![
        o.clone(),
        Origin::Param(OriginParamId::pack_binder()),
        Origin::SelfParam,
        Origin::Of(OriginParamId(1)),
        place(3, Vec::new()),
        place(
            3,
            vec![
                OriginSeg::Field("names".to_string()),
                OriginSeg::AnyIndex,
                OriginSeg::Element(ElementIndex::Known(2)),
                OriginSeg::Interior("element".into()),
                OriginSeg::Subtree,
            ],
        ),
        Origin::Union(vec![o.clone(), place(4, Vec::new()), Origin::Static]),
        Origin::Union(Vec::new()),
        Origin::Static,
        Origin::Untracked { mutable: true },
        Origin::Untracked { mutable: false },
        Origin::Unbound,
        Origin::MutCast(Box::new(o.clone()), LitOriginMut::Known(false)),
        Origin::MutCast(Box::new(Origin::Static), LitOriginMut::Expr(mutable)),
        Origin::Projected(
            Box::new(o),
            vec![
                OriginSeg::Interior(InteriorTag::Expr(name)),
                OriginSeg::Element(ElementIndex::Expr(i)),
            ],
        ),
        Origin::Projected(Box::new(Origin::SelfParam), vec![OriginSeg::Subtree]),
        Origin::Projected(
            Box::new(Origin::Of(OriginParamId(1))),
            vec![OriginSeg::Field("x".to_string())],
        ),
        Origin::UnsafeAny { mutable: true },
        Origin::UnsafeAny { mutable: false },
        Origin::Implicit { depth: 0, index: 2 },
        Origin::Implicit { depth: 1, index: 0 },
    ]
}

fn context() -> Context {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    ctx
}

/// Every [`Origin`] form's name; a new form fails to compile here until a
/// sample covers it.
fn form_name(origin: &Origin) -> &'static str {
    match origin {
        Origin::Param(_) => "Param",
        Origin::SelfParam => "SelfParam",
        Origin::Place(_) => "Place",
        Origin::Union(_) => "Union",
        Origin::Static => "Static",
        Origin::Untracked { .. } => "Untracked",
        Origin::Unbound => "Unbound",
        Origin::MutCast(..) => "MutCast",
        Origin::Projected(..) => "Projected",
        Origin::UnsafeAny { .. } => "UnsafeAny",
        Origin::Of(_) => "Of",
        Origin::Implicit { .. } => "Implicit",
    }
}

const FORMS: usize = 12;

fn key(ctx: &Context, origin: &Origin) -> OriginKey {
    import_origin(ctx, origin).unwrap_or_else(|error| panic!("`{origin}`: {error}"))
}

/// Every [`samples`] origin a program can hold, projections of one place and
/// of one binder beside it, and unions and casts of those: no `origin_of(o)`
/// is projected, since its projection is `o`'s.
fn related(params: &ParamContext) -> Vec<Origin> {
    let i = binder_expr(params, 0, "i", MetaTy::int());
    let paths = [
        vec![OriginSeg::Field("a".to_string())],
        vec![OriginSeg::AnyIndex],
        vec![OriginSeg::Element(ElementIndex::Known(0))],
        vec![OriginSeg::Element(ElementIndex::Known(1))],
        vec![OriginSeg::Element(ElementIndex::Expr(i))],
        vec![OriginSeg::Interior("element".into())],
        vec![OriginSeg::Subtree],
        vec![OriginSeg::Interior("element".into()), OriginSeg::Subtree],
        vec![
            OriginSeg::Field("a".to_string()),
            OriginSeg::Element(ElementIndex::Known(1)),
        ],
    ];
    let mut origins = samples(params);
    origins.retain(
        |origin| !matches!(origin, Origin::Projected(base, _) if matches!(**base, Origin::Of(_))),
    );
    for base in [place(3, Vec::new()), Origin::Param(OriginParamId(0))] {
        origins.extend(paths.iter().map(|path| base.clone().reprojected(path)));
    }
    let mutable = LitOriginMut::Known(true);
    origins.extend([
        Origin::union([place(3, paths[0].clone()), place(4, Vec::new())]),
        Origin::union([
            Origin::Implicit { depth: 0, index: 2 },
            Origin::Param(OriginParamId(0)),
        ]),
        Origin::mut_cast(Origin::Implicit { depth: 0, index: 2 }, mutable.clone()),
        Origin::mut_cast(place(3, paths[6].clone()), mutable),
        Origin::Implicit { depth: 0, index: 2 }.reprojected(&paths[7]),
    ]);
    origins
}

fn binder_expr(params: &ParamContext, slot: usize, name: &str, meta: MetaTy) -> ParamExpr {
    params.decl_ref(ParamId::new("f", slot), name, meta)
}

fn place(root: u32, path: Vec<OriginSeg>) -> Origin {
    Origin::Place(OriginPlace {
        root: OwnerId(root),
        path,
    })
}

#[test]
fn samples_cover_every_form() {
    let params = ParamContext::shared();
    let forms: std::collections::BTreeSet<_> = samples(&params).iter().map(form_name).collect();
    assert_eq!(forms.len(), FORMS, "{forms:?}");
}

/// Each sample imports to one key, which is spelled as the sample is.
#[test]
fn every_form_imports_to_one_key() {
    let params = ParamContext::shared();
    let ctx = context();
    for origin in samples(&params) {
        let key =
            import_origin(&ctx, &origin).unwrap_or_else(|error| panic!("`{origin}`: {error}"));
        assert_eq!(import_origin(&ctx, &origin).expect("imports again"), key);
        assert_eq!(source(&ctx, key).to_string(), origin.to_string());
    }
}

/// Each sample, as a reference's origin at each permission, prints to a text
/// that parses, in a fresh context, to the handle it imports to there.
#[test]
fn references_round_trip_through_print_and_parse() {
    let params = ParamContext::shared();
    let source = context();
    let mutabilities = [
        Mutability::Immutable,
        Mutability::Mutable,
        Mutability::param(ParamRef {
            id: ParamId::new("g", 3),
            name: "m".into(),
        }),
    ];
    for origin in samples(&params) {
        for mutability in &mutabilities {
            let ty: Ty = TyKind::Ref(RefTy {
                referent: Ty::int(),
                origin: origin.clone(),
                mutability: mutability.clone(),
                address_space: AddressSpaceSlot::GENERIC,
            })
            .into();
            let handle =
                import_type(&source, &ty).unwrap_or_else(|error| panic!("`{ty}`: {error}"));
            let text = handle.disp(&source).to_string();
            let mut target = context();
            let parsed = parse_from_str(TypeHandle::parser(()), &mut target, &text)
                .unwrap_or_else(|error| panic!("`{text}` does not parse: {error}"));
            assert_eq!(parsed.disp(&target).to_string(), text);
            assert_eq!(import_type(&target, &ty).expect("re-imports"), parsed);
            assert_eq!(spelled_type(&target, parsed), ty.to_string(), "{text}");
        }
    }
}

/// A reference's mutability is its origin's type: one origin at two
/// permissions is one key under two types.
#[test]
fn a_reference_holds_its_mutability_as_the_origin_type() {
    let ctx = context();
    let origin = Origin::Param(OriginParamId(0));
    let imm = TypedOrigin::import(&ctx, &origin, &Mutability::Immutable).expect("imports");
    let mutable = TypedOrigin::import(&ctx, &origin, &Mutability::Mutable).expect("imports");
    assert_eq!(imm.origin, mutable.origin);
    assert_ne!(imm.ty, mutable.ty);
    assert_eq!(imm.origin, import_origin(&ctx, &origin).expect("imports"));
    let typed = |known| origin_type(&ctx, &LitOriginMut::Known(known)).expect("imports");
    assert_eq!((imm.ty, mutable.ty), (typed(false), typed(true)));
}

/// Equal sub-origins share one key.
#[test]
fn equal_sub_origins_share_one_key() {
    let ctx = context();
    let field = place(3, vec![OriginSeg::Field("a".to_string())]);
    let deeper = place(
        3,
        vec![OriginSeg::Field("a".to_string()), OriginSeg::Subtree],
    );
    let OriginPayload::Subtree(base) = import_origin(&ctx, &deeper)
        .expect("imports")
        .get(&ctx)
        .clone()
    else {
        panic!("a subtree");
    };
    assert_eq!(base, import_origin(&ctx, &field).expect("imports"));
}

/// Two origins overlap exactly where the check's own do.
#[test]
fn origins_overlap_as_the_checks_own_do() {
    let params = ParamContext::shared();
    let ctx = context();
    let origins = related(&params);
    for left in &origins {
        for right in &origins {
            assert_eq!(
                overlaps(&ctx, key(&ctx, left), key(&ctx, right)),
                left.overlaps(right),
                "`{left}` and `{right}`"
            );
        }
    }
}

/// Each rule over one origin answers as the check's own does.
#[test]
fn a_rule_over_one_origin_answers_as_the_checks_own_does() {
    let params = ParamContext::shared();
    let ctx = context();
    for origin in related(&params) {
        let held = key(&ctx, &origin);
        assert_eq!(is_untracked(&ctx, held), origin.is_untracked(), "{origin}");
        assert_eq!(
            without_subtree(&ctx, held),
            key(&ctx, &origin.without_subtree()),
            "{origin}"
        );
        assert_eq!(
            symbolic_cast(&ctx, held),
            (origin.symbolic_cast_mutability())
                .map(|read| import_key(&ctx, read).expect("imports")),
            "{origin}"
        );
    }
}

/// Each rule over an origin's root and its steps answers as the check's own
/// does.
#[test]
fn a_rule_over_a_projection_answers_as_the_checks_own_does() {
    let params = ParamContext::shared();
    let ctx = context();
    for origin in related(&params) {
        let held = key(&ctx, &origin);
        let steps = |path: &[OriginSeg]| import_path(&ctx, path).expect("imports");
        let path = match origin.uncast() {
            Origin::Place(place) => place.path.as_slice(),
            Origin::Projected(_, path) => path.as_slice(),
            _ => &[],
        };
        assert_eq!(
            ends_in_subtree(&ctx, held),
            path.last() == Some(&OriginSeg::Subtree),
            "{origin}"
        );
        assert_eq!(
            binder_projection(&ctx, held),
            (origin.binder_projection()).map(|(id, path)| (id, steps(path))),
            "{origin}"
        );
        let cast = match &origin {
            Origin::MutCast(base, mutability) => Some((base, mutability)),
            _ => None,
        };
        assert_eq!(
            cast_parts(&ctx, held).map(|(base, _)| base),
            cast.map(|(base, _)| key(&ctx, base)),
            "{origin}"
        );
    }
}

/// An origin that ends in a projection is the origin below it, and one that
/// does not is none.
#[test]
fn a_projection_is_dropped_where_an_origin_ends_in_it() {
    let ctx = context();
    let tag = || OriginSeg::Interior("tag".into());
    let field = || OriginSeg::Field("a".to_string());
    let below = |base, path| Origin::Projected(Box::new(base), path);
    let binder = || Origin::Param(OriginParamId(0));
    let tail = [tag()];
    for (origin, tail, base) in [
        (
            place(1, vec![field(), tag()]),
            &tail[..],
            Some(place(1, vec![field()])),
        ),
        (below(binder(), vec![tag()]), &tail[..], Some(binder())),
        (place(1, vec![field()]), &tail[..], None),
        (binder(), &tail[..], None),
        (below(Origin::SelfParam, vec![tag()]), &tail[..], None),
        (Origin::Static, &tail[..], None),
        (Origin::Static, &[][..], Some(Origin::Static)),
    ] {
        let steps = import_path(&ctx, tail).expect("imports");
        assert_eq!(
            without_projection(&ctx, key(&ctx, &origin), &steps),
            base.map(|base| key(&ctx, &base)),
            "`{origin}`"
        );
    }
}

/// An origin names no binder where it is a place or untracked storage, or a
/// union of those, below its casts.
#[test]
fn a_place_and_untracked_storage_name_no_binder() {
    let ctx = context();
    let x = || place(1, Vec::new());
    let binder = || Origin::Param(OriginParamId(0));
    for (origin, expected) in [
        (x(), true),
        (Origin::immutable(x()), true),
        (Origin::Static, true),
        (Origin::Untracked { mutable: true }, true),
        (Origin::UnsafeAny { mutable: false }, true),
        (Origin::Union(vec![x(), Origin::Static]), true),
        (Origin::Union(vec![binder(), x()]), false),
        (Origin::Union(Vec::new()), false),
        (binder(), false),
        (Origin::SelfParam, false),
        (Origin::Unbound, false),
    ] {
        assert_eq!(
            names_no_binder(&ctx, key(&ctx, &origin)),
            expected,
            "`{origin}`"
        );
    }
}

/// Upstream's named origins are raw attributes: the mutability is the operand
/// a `{}` hole holds, or the spelled one.
#[test]
fn a_named_origin_is_read_back_from_its_attribute() {
    let ctx = context();
    let shape = |attribute: &str| attribute.split_whitespace().collect::<String>();
    for (origin, mutable) in [
        (Origin::UnsafeAny { mutable: true }, true),
        (Origin::Untracked { mutable: false }, false),
        (Origin::Static, false),
    ] {
        let origin = key(&ctx, &origin);
        let spelled = attribute(&ctx, origin, mutable).expect("a named origin");
        assert_eq!(
            of_attribute(&ctx, &shape(&spelled), None),
            Some((origin, mutable))
        );
    }
    assert_eq!(
        of_attribute(&ctx, "#lit.origin.union<>:!lit.origin<{}>", Some(true)),
        Some((untracked(&ctx, true), true))
    );
    // The static constants' origin is immutable, and another field of the
    // static origin is no named origin.
    let constants = shape(STATIC_CONSTANTS_ATTRIBUTE);
    assert_eq!(
        of_attribute(&ctx, &format!("{constants}:!lit.origin<{{}}>"), Some(true)),
        None
    );
    let other = "#lit.origin.field<#lit.static.origin:!lit.origin<false>,\"x\">:!lit.origin<false>";
    assert_eq!(of_attribute(&ctx, other, None), None);
    let binder = key(&ctx, &Origin::Param(OriginParamId(0)));
    assert_eq!(attribute(&ctx, binder, true), None);
}

/// A re-applied projection gives the origin the check's own gives, over every
/// operand.
#[test]
fn a_reprojection_gives_the_origin_the_checks_own_gives() {
    let params = ParamContext::shared();
    let ctx = context();
    let path = [OriginSeg::Interior("tag".into()), OriginSeg::Subtree];
    let steps = import_path(&ctx, &path).expect("imports");
    for operand in &related(&params) {
        assert_eq!(
            reprojected(&ctx, key(&ctx, operand), &steps),
            key(&ctx, &operand.clone().reprojected(&path)),
            "below `{operand}`"
        );
    }
}

/// A call puts its operands' origins in the signature's implicit ones,
/// through a union, a projection, and a cast, each canonical again. One it
/// leaves open, and one of an enclosing signature, stay as they are.
#[test]
fn implicit_origins_take_the_operands() {
    let ctx = context();
    let implicit = |depth, index| Origin::Implicit { depth, index };
    let field = |name: &str| OriginSeg::Field(name.to_string());
    let (x, y) = (place(1, Vec::new()), place(2, vec![field("n")]));
    let cast = |base| Origin::MutCast(Box::new(base), LitOriginMut::Known(false));
    let below = Origin::Projected(Box::new(implicit(0, 1)), vec![field("m")]);
    for (declared, bound) in [
        (implicit(0, 0), x.clone()),
        (implicit(0, 3), implicit(0, 3)),
        (implicit(1, 0), implicit(1, 0)),
        (
            Origin::Union(vec![implicit(0, 0), implicit(0, 1)]),
            Origin::union([x.clone(), y.clone()]),
        ),
        (Origin::Union(vec![implicit(0, 0), x.clone()]), x.clone()),
        (below, place(2, vec![field("n"), field("m")])),
        (cast(implicit(0, 0)), Origin::immutable(x.clone())),
        (cast(implicit(0, 2)), Origin::Static),
    ] {
        let substituted = substitute_implicit(&ctx, key(&ctx, &declared), &|index| match index {
            0 => Some(key(&ctx, &x)),
            1 => Some(key(&ctx, &y)),
            2 => Some(key(&ctx, &Origin::Static)),
            _ => None,
        });
        assert_eq!(substituted, key(&ctx, &bound), "`{declared}`");
    }
}

/// A type behind one more implicit origin names each of its signature's one
/// later, and a function type in it keeps its own.
#[test]
fn a_type_behind_an_implicit_origin_names_each_one_later() {
    let ctx = context();
    let over = |referent: Ty, index| {
        Ty::lit_ref(RefTy {
            referent,
            origin: Origin::union([
                Origin::Implicit { depth: 0, index },
                Origin::Implicit { depth: 1, index },
            ]),
            mutability: Mutability::Immutable,
            address_space: AddressSpaceSlot::GENERIC,
        })
    };
    let held = |ty: &Ty| import_type(&ctx, ty).expect("imports");
    let behind = behind_implicit(&ctx, held(&over(Ty::int(), 1)), 1).expect("moves");
    let expected = Ty::lit_ref(RefTy {
        referent: Ty::int(),
        origin: Origin::union([
            Origin::Implicit { depth: 0, index: 2 },
            Origin::Implicit { depth: 1, index: 1 },
        ]),
        mutability: Mutability::Immutable,
        address_space: AddressSpaceSlot::GENERIC,
    });
    assert_eq!(behind, held(&expected));
    let callable = held(&over(Ty::int(), 0));
    let callable: TypeHandle = FuncSignature {
        arguments: Vec::new(),
        variadic: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        result: callable,
        effects: FnEffects {
            throws: false,
            refresult: true,
        },
        error: None,
        origins: FnOriginMetadata {
            implicit_origins: 1,
            environment: PayloadEnvironment::Thin,
        },
    }
    .build(&ctx)
    .map(|func| FuncType::get(&ctx, func.values, func.metadata, func.args).into())
    .expect("builds");
    assert_eq!(behind_implicit(&ctx, callable, 1), Ok(callable));
}

/// A rule that refuses a part refuses the origin.
#[test]
fn a_refused_part_refuses_the_origin() {
    let ctx = context();
    let origin = Origin::union([Origin::Param(OriginParamId(0)), Origin::Static]);
    let refused = try_replace_origins(&ctx, key(&ctx, &origin), &|part| match part.get(&ctx) {
        OriginPayload::Binder(_) => Err("no origin".to_string()),
        _ => Ok(None),
    });
    assert_eq!(refused, Err("no origin".to_string()));
}

/// A mutability slot answers as the check's own mutability does.
#[test]
fn a_mutability_slot_answers_as_the_checks_own_does() {
    let ctx = context();
    let binder = |slot, name: &str| {
        Mutability::param(ParamRef {
            id: ParamId::new("g", slot),
            name: name.into(),
        })
    };
    let mutabilities = [
        Mutability::Immutable,
        Mutability::Mutable,
        Mutability::unsolved(),
        binder(3, "m"),
        binder(3, "renamed"),
        binder(4, "x_is_mut"),
        binder(3, "m").and(&binder(4, "n")).expect("two `Bool`s"),
    ];
    let slot = |mutability: &Mutability| OriginMutSlot::import(&ctx, mutability).expect("imports");
    assert_eq!(slot(&Mutability::unsolved()), OriginMutSlot::unsolved(&ctx));
    for mutability in &mutabilities {
        let held = slot(mutability);
        assert_eq!(held.is_unsolved(&ctx), mutability.is_unsolved());
        assert_eq!(held.reads_binder(&ctx), mutability.binder().is_some());
        let argument = import_key(&ctx, &mutability.mut_argument()).expect("imports");
        assert_eq!(held.argument(&ctx), argument);
        assert_eq!(
            OriginMutSlot::of_argument(&ctx, argument),
            Some(held.clone())
        );
        for other in &mutabilities {
            assert_eq!(held.is_same(&ctx, &slot(other)), mutability == other);
            assert_eq!(
                held.and(&ctx, &slot(other)),
                mutability.and(other).as_ref().map(slot)
            );
        }
    }
}

/// An origin spelled a second way is refused on import.
#[test]
fn import_refuses_a_non_canonical_projection() {
    let ctx = context();
    let o = Origin::Param(OriginParamId(0));
    for origin in [
        Origin::Projected(Box::new(o.clone()), Vec::new()),
        Origin::Projected(Box::new(place(3, Vec::new())), vec![OriginSeg::Subtree]),
        Origin::Projected(
            Box::new(Origin::Projected(Box::new(o), vec![OriginSeg::Subtree])),
            vec![OriginSeg::Subtree],
        ),
        Origin::Projected(Box::new(Origin::Static), vec![OriginSeg::Subtree]),
    ] {
        assert!(import_origin(&ctx, &origin).is_err(), "`{origin}`");
    }
}
