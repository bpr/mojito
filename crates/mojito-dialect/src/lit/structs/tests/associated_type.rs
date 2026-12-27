//! A struct's associated type at the arguments of an instance.

use mojito_types::ct::CtValue;
use mojito_types::origin::{Origin, OriginParamId};
use mojito_types::param_expr::{MetaTy, ParamContext, ParamId, ParamRef};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{OriginMutability, Ty, TyArg, TyKind};

use super::*;
use crate::types::import_ty_args;

/// Assert that the member `name` of `declaration` at `arguments`, applied to
/// `args`, names `expected`.
fn assert_associated_type(
    (declaration, arguments, name, args): (&StructDeclaration, &[TyArg], &str, &[TyArg]),
    expected: Option<Ty>,
) {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    let op = import_struct(&mut ctx, &mut Legaliser::default(), declaration).expect("imports");
    let arguments = import_ty_args(&ctx, arguments).expect("imports");
    let args = import_ty_args(&ctx, args).expect("imports");
    let expected = expected.map(|ty| import_type(&ctx, &ty).expect("imports"));
    let named = op.associated_type(&ctx, &arguments, name, &args, None);
    assert_eq!(named, expected);
}

fn over(name: &str, origin: Origin) -> Ty {
    TyKind::Struct(SymbolRef::new(name), vec![TyArg::origin(origin)]).into()
}

fn declaration(
    origin_params: Vec<OriginParamId>,
    associated_types: Vec<(String, Ty)>,
    parameterized_associated_types: Vec<ParameterizedAssociatedType>,
) -> StructDeclaration {
    StructDeclaration {
        name: "Bag".into(),
        module: String::new(),
        fields: Vec::new(),
        param_decls: origin_params
            .into_iter()
            .map(|origin| ParamDecl::Origin {
                id: ParamId::new("Bag", origin.0 as usize),
                name: format!("o{}", origin.0),
                origin,
                mutability: OriginMutability::Fixed(false),
                infer_only: false,
                keyword_only: false,
                lit: false,
                mlir_origin: None,
            })
            .collect(),
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
        conformances: Vec::new(),
        declared: Vec::new(),
        register_passable: false,
        transparent_wrapper: false,
        associated_types,
        parameterized_associated_types,
        associated_values: Vec::new(),
        parameterized_associated_values: Vec::new(),
        members: Vec::new(),
        witness_tables: Vec::new(),
    }
}

/// `Bag[mut: Bool, //, o: Origin[mut=mut]]` whose
/// `IteratorType[iterable_mut: Bool, //, iterable_origin:
/// Origin[mut=iterable_mut]]` is `template`, `o` and the member's
/// origin numbered as the check numbers them.
fn bag(origin_params: Vec<OriginParamId>, template: Ty) -> StructDeclaration {
    declaration(
        origin_params,
        Vec::new(),
        vec![ParameterizedAssociatedType {
            name: "IteratorType".into(),
            params: vec![
                AssociatedParameter::Value(member_mut()),
                AssociatedParameter::Origin(OriginParamId(2)),
            ],
            template,
        }],
    )
}

/// The `iterable_mut` binder of [`bag`]'s member.
fn member_mut() -> ParamRef {
    param("Bag.IteratorType", "iterable_mut")
}

/// The whole application `IteratorType[mutable, origin]` of [`bag`]'s
/// member.
fn applied(mutable: bool, origin: Origin) -> [TyArg; 2] {
    [TyArg::value(CtValue::Bool(mutable)), TyArg::origin(origin)]
}

/// `BagIter[iterable_mut, origin]`, its `mut=` slot reading the
/// member's own binder.
fn bag_iter(origin: Origin) -> Ty {
    let read = ParamContext::detached().decl_ref(
        member_mut().id,
        "iterable_mut",
        MetaTy::Value(Ty::bool()),
    );
    TyKind::Struct(
        SymbolRef::new("BagIter"),
        vec![TyArg::expr(read), TyArg::origin(origin)],
    )
    .into()
}

fn param(owner: &str, name: &str) -> ParamRef {
    ParamRef {
        id: ParamId::new(owner, 0),
        name: name.into(),
    }
}

fn param_ty(binder: ParamRef) -> Ty {
    TyKind::Param {
        binder,
        bounds: Vec::new(),
        callable_bound: None,
        trait_param: None,
    }
    .into()
}

/// `Box[T]` whose `Wrap[U]` is `Pair[Self.T, U]`, or whose `Wrap[n:
/// Int]` is `Pair[Self.T, n]` when `value` is set.
fn boxed(value: bool) -> StructDeclaration {
    let t = param("Box", "T");
    let u = param("Box.Wrap", "U");
    let (parameter, argument) = if value {
        let read = ParamContext::detached().decl_ref(u.id.clone(), "n", MetaTy::Value(Ty::int()));
        (AssociatedParameter::Value(u), TyArg::expr(read))
    } else {
        (AssociatedParameter::Type(u.clone()), TyArg::Ty(param_ty(u)))
    };
    let mut boxed = declaration(
        Vec::new(),
        Vec::new(),
        vec![ParameterizedAssociatedType {
            name: "Wrap".into(),
            params: vec![parameter],
            template: TyKind::Struct(
                SymbolRef::new("Pair"),
                vec![TyArg::Ty(param_ty(t.clone())), argument],
            )
            .into(),
        }],
    );
    boxed.param_decls = vec![ParamDecl::Type {
        id: t.id,
        name: "T".into(),
        bounds: Vec::new(),
        trait_param: None,
        callable_bound: None,
        default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    }];
    boxed
}

#[test]
fn an_associated_type_binds_the_struct_s_own_origin() {
    let bag = bag(
        vec![OriginParamId(1)],
        over("BagIter", Origin::Param(OriginParamId(1))),
    );
    let instance = [TyArg::origin(Origin::Static)];
    let member = applied(false, Origin::Unbound);
    assert_associated_type(
        (&bag, &instance, "IteratorType", &member),
        Some(over("BagIter", Origin::Static)),
    );
}

#[test]
fn a_self_iterator_binds_its_own_origin() {
    let walk = bag(
        vec![OriginParamId(1)],
        over("Bag", Origin::Param(OriginParamId(1))),
    );
    let instance = [TyArg::origin(Origin::Static)];
    let member = applied(false, Origin::Static);
    assert_associated_type(
        (&walk, &instance, "IteratorType", &member),
        Some(over("Bag", Origin::Static)),
    );
    let unparameterized = declaration(
        vec![OriginParamId(1)],
        vec![("Walk".into(), over("Bag", Origin::Param(OriginParamId(1))))],
        Vec::new(),
    );
    assert_associated_type(
        (&unparameterized, &instance, "Walk", &[]),
        Some(over("Bag", Origin::Static)),
    );
}

#[test]
fn a_member_s_type_parameter_is_bound() {
    let boxed = boxed(false);
    assert_associated_type(
        (
            &boxed,
            &[TyArg::Ty(Ty::bool())],
            "Wrap",
            &[TyArg::Ty(Ty::int())],
        ),
        Some(
            TyKind::Struct(
                SymbolRef::new("Pair"),
                vec![TyArg::Ty(Ty::bool()), TyArg::Ty(Ty::int())],
            )
            .into(),
        ),
    );
}

#[test]
fn a_member_s_value_parameter_is_bound() {
    let boxed = boxed(true);
    assert_associated_type(
        (
            &boxed,
            &[TyArg::Ty(Ty::bool())],
            "Wrap",
            &[TyArg::value(CtValue::Int(3))],
        ),
        Some(
            TyKind::Struct(
                SymbolRef::new("Pair"),
                vec![TyArg::Ty(Ty::bool()), TyArg::value(CtValue::Int(3))],
            )
            .into(),
        ),
    );
}

#[test]
fn a_member_s_own_mutability_is_bound() {
    let bag = bag(
        vec![OriginParamId(1)],
        bag_iter(Origin::Param(OriginParamId(2))),
    );
    let instance = [TyArg::origin(Origin::Static)];
    let closed = |mutable| {
        TyKind::Struct(
            SymbolRef::new("BagIter"),
            vec![
                TyArg::value(CtValue::Bool(mutable)),
                TyArg::origin(Origin::Static),
            ],
        )
        .into()
    };
    for mutable in [true, false] {
        assert_associated_type(
            (
                &bag,
                &instance,
                "IteratorType",
                &applied(mutable, Origin::Static),
            ),
            Some(closed(mutable)),
        );
    }
    let deferred = TyArg::expr(ParamContext::detached().decl_ref(
        member_mut().id,
        "iterable_mut",
        MetaTy::Value(Ty::bool()),
    ));
    assert_associated_type(
        (
            &bag,
            &instance,
            "IteratorType",
            &[deferred.clone(), TyArg::origin(Origin::Unbound)],
        ),
        Some(
            TyKind::Struct(
                SymbolRef::new("BagIter"),
                vec![deferred, TyArg::origin(Origin::Unbound)],
            )
            .into(),
        ),
    );
    assert_associated_type(
        (
            &bag,
            &instance,
            "IteratorType",
            &[TyArg::origin(Origin::Static)],
        ),
        None,
    );
}

#[test]
fn an_instance_over_its_own_origin_keeps_the_binder() {
    let bag = bag(
        vec![OriginParamId(1)],
        over("BagIter", Origin::Param(OriginParamId(1))),
    );
    let own = [TyArg::origin(Origin::Param(OriginParamId(1)))];
    let member = applied(false, Origin::Static);
    assert_associated_type(
        (&bag, &own, "IteratorType", &member),
        Some(over("BagIter", Origin::Param(OriginParamId(1)))),
    );
    assert_associated_type((&bag, &[], "IteratorType", &member), None);
}
