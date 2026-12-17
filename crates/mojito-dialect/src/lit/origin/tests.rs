use super::*;
use mojito_types::origin::RefTy;
use mojito_types::param_expr::{MetaTy, ParamContext, ParamExpr, ParamId, ParamRef};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind};
use pliron::parsable::{Parsable, parse_from_str};
use pliron::printable::Printable;

use crate::types::{ExportContext, export_type, import_type};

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
    }
}

const FORMS: usize = 11;

fn binder_expr(params: &ParamContext, slot: usize, name: &str, meta: MetaTy) -> ParamExpr {
    params.register(ParamId::new("f", slot), name, meta)
}

fn place(root: u32, path: Vec<OriginSeg>) -> Origin {
    Origin::Place(OriginPlace {
        root: OwnerId(root),
        path,
    })
}

/// At least one origin of every form, each projection step and operand
/// kind included.
fn samples(params: &ParamContext) -> Vec<Origin> {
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
                OriginSeg::Element(ElementIndex::Binder(1)),
                OriginSeg::Interior(InteriorTag::Binder(0)),
            ],
        ),
        Origin::Projected(Box::new(Origin::SelfParam), vec![OriginSeg::Subtree]),
        Origin::Projected(
            Box::new(Origin::Of(OriginParamId(1))),
            vec![OriginSeg::Field("x".to_string())],
        ),
        Origin::UnsafeAny { mutable: true },
        Origin::UnsafeAny { mutable: false },
    ]
}

#[test]
fn samples_cover_every_form() {
    let params = ParamContext::new();
    let forms: std::collections::BTreeSet<_> = samples(&params).iter().map(form_name).collect();
    assert_eq!(forms.len(), FORMS, "{forms:?}");
}

/// Each sample exports to itself, and imports again to the key it was.
#[test]
fn every_form_round_trips() {
    let params = ParamContext::new();
    let ctx = context();
    for origin in samples(&params) {
        let key =
            import_origin(&ctx, &origin).unwrap_or_else(|error| panic!("`{origin}`: {error}"));
        assert_eq!(import_origin(&ctx, &origin).expect("imports again"), key);
        let exported =
            export_origin(&ctx, &ExportContext::from(params.clone()), key).expect("exports");
        assert_eq!(exported, origin);
        assert_eq!(exported.to_string(), origin.to_string());
        assert_eq!(import_origin(&ctx, &exported).expect("re-imports"), key);
    }
}

/// Each sample, as a reference's origin at each permission, prints, parses
/// back in a fresh context, and exports to itself.
#[test]
fn references_round_trip_through_print_and_parse() {
    let params = ParamContext::new();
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
            let exported = export_type(&target, &ExportContext::from(params.clone()), parsed)
                .expect("exports");
            assert_eq!(exported, ty, "{text}");
            assert_eq!(exported.to_string(), ty.to_string(), "{text}");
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
    let params = ParamContext::detached();
    assert_eq!(
        mutable
            .export(&ctx, &ExportContext::from(params.clone()))
            .expect("exports"),
        (origin, Mutability::Mutable)
    );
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

/// Shapes export would not give back are refused on import.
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

/// The static root alone, or any field of it but `__constants__`, is no
/// MIR origin.
#[test]
fn export_refuses_a_bare_static_root() {
    let ctx = context();
    let params = ParamContext::detached();
    let root = Uniqued::new(&ctx, OriginPayload::StaticRoot);
    let other = Uniqued::new(
        &ctx,
        OriginPayload::Field {
            base: root,
            name: "globals".to_string(),
        },
    );
    assert!(export_origin(&ctx, &ExportContext::from(params.clone()), root).is_err());
    assert!(export_origin(&ctx, &ExportContext::from(params.clone()), other).is_err());
}
