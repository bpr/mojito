//! Each step of a list under construction gives the list it is meant to, spelled
//! as `ParamDecl`s and imported.

use mojito_ast::lang_items::LangItem;
use mojito_types::ct::CtValue;
use mojito_types::origin::{CallableEnvironment, OriginParamId};
use mojito_types::param_expr::ParamContext;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    CallableDefault, ConstraintOperand, FuncTy, GenericConstraint, OriginMutability, ParamDecl, Ty,
    TyArg, TyKind, reown_as_own_parameters,
};

use super::*;
use crate::kgen::func::import_generator;
use crate::kgen::param::generator::closed;
use crate::kgen::pog::import_constraint;
use crate::types::{dyn_cast, import_ty_args};

fn context() -> Context {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    ctx
}

fn binder(slot: usize, name: &str) -> ParamRef {
    ParamRef {
        id: ParamId::new("f", slot),
        name: name.into(),
    }
}

fn type_param(slot: usize, name: &str, infer_only: bool) -> ParamDecl {
    ParamDecl::Type {
        id: ParamId::new("f", slot),
        name: name.to_string(),
        bounds: vec!["Copyable".to_string()],
        trait_param: None,
        callable_bound: None,
        default: None,
        infer_only,
        keyword_only: false,
        variadic: name.starts_with('*'),
        constraints: Vec::new(),
    }
}

fn value_param(slot: usize, name: &str, ty: Ty) -> ParamDecl {
    ParamDecl::Value {
        id: ParamId::new("f", slot),
        name: name.to_string(),
        ty,
        default: None,
        callable_default: None,
        infer_only: false,
        keyword_only: false,
        variadic: name.starts_with('*'),
        constraints: Vec::new(),
    }
}

/// The list `<pack>.values` of the values of a pack of `element`s.
fn value_list(slot: usize, name: &str, element: Ty) -> ParamDecl {
    let mut list = value_param(slot, name, TyKind::ParamList(element).into());
    if let ParamDecl::Value { infer_only, .. } = &mut list {
        *infer_only = true;
    }
    list
}

/// The list `<pack>.values` of the types of the pack `pack`.
fn type_list(slot: usize, name: &str) -> ParamDecl {
    let mut list = type_param(slot, name, true);
    if let ParamDecl::Type { variadic, .. } = &mut list {
        *variadic = true;
    }
    list
}

/// The visible parameter of the pack whose list is `list`: a `ParameterList`
/// or a `TypeList` of `held` over the list.
fn visible_pack(slot: usize, name: &str, held: TyArg, list: &ParamDecl) -> ParamDecl {
    let (item, read) = match list {
        ParamDecl::Type { .. } => (LangItem::TypeList, list.list_reference(list.id())),
        _ => (LangItem::ParameterList, list.reference()),
    };
    let ty = TyKind::Struct(SymbolRef::from(item), vec![held, TyArg::expr(read)]);
    value_param(slot, name, ty.into())
}

fn origin_param(slot: usize, name: &str, mutability: OriginMutability, raw: bool) -> ParamDecl {
    ParamDecl::Origin {
        id: ParamId::new("f", slot),
        name: name.to_string(),
        origin: OriginParamId(u32::try_from(slot).expect("small")),
        mutability,
        infer_only: false,
        keyword_only: false,
        lit: raw,
        mlir_origin: (!raw).then(|| OriginParamId(1)),
    }
}

fn param_type(slot: usize, name: &str) -> Ty {
    let TyArg::Ty(ty) = type_param(slot, name, false).own_argument() else {
        panic!("a type parameter's own argument is its type");
    };
    ty
}

/// `def(T) -> T` over the type parameter `T` declared at `slot`.
fn callable(slot: usize) -> Ty {
    TyKind::Func(Box::new(FuncTy {
        environment: CallableEnvironment::Thin,
        params: vec![param_type(slot, "T")],
        names: vec![String::new()],
        ret: param_type(slot, "T"),
        required: vec![true],
        variadic: None,
        variadic_convention: None,
        kw_variadic: None,
        positional_only: Some(1),
        keyword_only: None,
        raises: false,
        error: None,
        conventions: vec![None],
        returns_reference: false,
        implicit_origins: 0,
        defaults: None,
    }))
    .into()
}

fn conforms(slot: usize, name: &str) -> GenericConstraint {
    GenericConstraint::Conforms {
        operand: ConstraintOperand::Param(binder(slot, name)),
        trait_name: "Hashable".to_string(),
    }
}

fn list(ctx: &Context, decls: &[ParamDecl]) -> ParamList {
    let handle = import_generator(ctx, decls, NoneType::get(ctx).into()).expect("imports");
    ParamList::of(&dyn_cast::<GeneratorType>(ctx, handle).expect("a generator"))
}

fn pack_trait(ctx: &Context, bound: &TyArg) -> PayloadTyArg {
    import_ty_args(ctx, std::slice::from_ref(bound))
        .expect("imports")
        .remove(0)
}

/// Placing the pack at `at` of `decls` gives `expected`, and moves each
/// parameter of a slot in `moves` to the one beside it.
fn assert_placed(
    ctx: &Context,
    (decls, at): (&[ParamDecl], usize),
    bound: &TyArg,
    (expected, moves): (&[ParamDecl], &[(usize, usize)]),
) {
    let mut made = list(ctx, decls);
    let moved = made
        .place_pack(ctx, at, &pack_trait(ctx, bound))
        .expect("places");
    let moves: Vec<_> = (moves.iter())
        .map(|(from, to)| (ParamId::new("f", *from), ParamId::new("f", *to)))
        .collect();
    assert_eq!(moved, moves);
    assert_eq!(made, list(ctx, expected));
}

/// `n: Int = 3`.
fn width(slot: usize) -> ParamDecl {
    let mut width = value_param(slot, "n", Ty::int());
    if let ParamDecl::Value { default, .. } = &mut width {
        *default = Some(
            ParamContext::shared()
                .constant(CtValue::Int(3))
                .expect("a constant"),
        );
    }
    width
}

#[test]
fn a_pack_is_placed_after_the_infer_only_parameters() {
    let ctx = context();
    let unbounded = TyArg::pack_trait(Vec::new());
    let element = param_type(0, "T");
    let first = type_param(0, "T", true);

    let list = value_list(1, "vs.values", element.clone());
    let visible = visible_pack(3, "*vs", TyArg::Ty(element.clone()), &list);
    assert_placed(
        &ctx,
        (
            &[
                first.clone(),
                width(1),
                value_param(2, "*vs", element.clone()),
            ],
            2,
        ),
        &unbounded,
        (&[first.clone(), list, width(2), visible], &[(1, 2), (2, 3)]),
    );

    let types = type_list(1, "Ts.values");
    let visible = visible_pack(3, "*Ts", unbounded.clone(), &types);
    let two = [first.clone(), types.clone(), width(2), visible];
    assert_placed(
        &ctx,
        (&[first.clone(), width(1), type_param(2, "*Ts", false)], 2),
        &unbounded,
        (&two, &[(1, 2), (2, 1)]),
    );

    let alone = type_list(0, "Ts.values");
    let visible = visible_pack(1, "*Ts", unbounded.clone(), &alone);
    assert_placed(
        &ctx,
        (&[type_param(0, "*Ts", false)], 0),
        &unbounded,
        (&[alone, visible], &[]),
    );

    // A second pack, whose list goes after the first's.
    let mut declared = two.to_vec();
    declared.push(value_param(4, "*vs", element.clone()));
    let more = value_list(2, "vs.values", element.clone());
    let visible = [
        visible_pack(4, "*Ts", unbounded.clone(), &types),
        visible_pack(5, "*vs", TyArg::Ty(element), &more),
    ];
    let expected: Vec<_> = [first, types, more, width(3)]
        .into_iter()
        .chain(visible)
        .collect();
    assert_placed(
        &ctx,
        (&declared, 4),
        &unbounded,
        (&expected, &[(2, 3), (3, 4), (4, 5)]),
    );
}

#[test]
fn a_pack_placed_before_others_moves_their_clauses_and_defaults() {
    fn constrained(mut decl: ParamDecl, clauses: Vec<GenericConstraint>) -> ParamDecl {
        *decl.constraints_mut().expect("no origin") = clauses;
        decl
    }
    let ctx = context();
    let first = |slot| {
        let clause = conforms(slot, "T");
        constrained(type_param(slot, "T", false), vec![clause.clone(), clause])
    };
    let last = |slot, over| {
        let decl = value_param(slot, "g", callable(over));
        constrained(decl, vec![conforms(over, "T")])
    };
    let list = value_list(0, "fs.values", callable(1));
    let visible = visible_pack(2, "*fs", TyArg::Ty(callable(1)), &list);
    assert_placed(
        &ctx,
        (
            &[first(0), value_param(1, "*fs", callable(0)), last(2, 0)],
            1,
        ),
        &TyArg::pack_trait(Vec::new()),
        (
            &[list, first(1), visible, last(3, 1)],
            &[(0, 1), (1, 2), (2, 3)],
        ),
    );
}

#[test]
fn a_type_pack_is_bounded_by_the_trait_a_moved_parameter_holds() {
    let ctx = context();
    let any_trait = Ty::new(TyKind::AnyTrait(vec!["Copyable".to_string()]));
    let bounded = |mut pack: ParamDecl, slot| {
        if let ParamDecl::Type { trait_param, .. } = &mut pack {
            *trait_param = Some(binder(slot, "Tr"));
        }
        pack
    };
    let bound = value_param(0, "Tr", any_trait.clone());
    let moved = value_param(1, "Tr", any_trait);
    let list = bounded(type_list(0, "Ts.values"), 1);
    let visible = visible_pack(2, "*Ts", TyArg::expr(moved.reference()), &list);
    assert_placed(
        &ctx,
        (&[bound.clone(), bounded(type_param(1, "*Ts", false), 0)], 1),
        &TyArg::expr(bound.reference()),
        (&[list, moved, visible], &[(0, 1), (1, 0)]),
    );
}

#[test]
fn a_moved_callable_default_names_the_moved_parameter() {
    let ctx = context();
    let mut later = value_param(2, "h", callable(0));
    if let ParamDecl::Value {
        callable_default, ..
    } = &mut later
    {
        *callable_default = Some(CallableDefault::Parameter(binder(1, "g")));
    }
    let mut made = list(
        &ctx,
        &[
            value_param(0, "*fs", Ty::int()),
            value_param(1, "g", Ty::int()),
            later,
        ],
    );
    let bound = pack_trait(&ctx, &TyArg::pack_trait(Vec::new()));
    made.place_pack(&ctx, 0, &bound).expect("places");
    let PogDefault::Callable(default) = made.generator().params.pogs[3].default else {
        panic!("a callable default");
    };
    assert_eq!(
        *default.get(&ctx),
        super::super::pog::CallableDefaultPayload::Parameter(
            super::super::param::PayloadBinder::from_ref(&binder(2, "g"))
        )
    );
}

#[test]
fn a_reference_by_spelling_is_bound_to_the_parameter_it_names() {
    let ctx = context();
    let decls = |m: ParamRef, g: ParamRef, t: ParamRef| {
        let mut first = value_param(3, "f", callable(4));
        if let ParamDecl::Value {
            callable_default, ..
        } = &mut first
        {
            *callable_default = Some(CallableDefault::Parameter(g));
        }
        let mut last = type_param(4, "T", false);
        if let ParamDecl::Type { constraints, .. } = &mut last {
            constraints.push(GenericConstraint::Conforms {
                operand: ConstraintOperand::Param(t),
                trait_name: "Hashable".to_string(),
            });
        }
        vec![
            value_param(0, "m", Ty::bool()),
            origin_param(1, "raw", OriginMutability::Binder(m.clone()), true),
            origin_param(2, "o", OriginMutability::Binder(m), false),
            first,
            last,
            value_param(5, "g", Ty::int()),
        ]
    };
    let unbound = ParamRef::unbound;
    let mut made = list(&ctx, &decls(unbound("m"), unbound("g"), unbound("T")));
    assert_eq!(
        made.params(&ctx).params()[2].declared_mutability(&ctx),
        None
    );
    made.bind_names(&ctx).expect("binds");
    let expected = decls(binder(0, "m"), binder(5, "g"), binder(4, "T"));
    assert_eq!(made, list(&ctx, &expected));
    assert!(made.params(&ctx).params()[0].is_mutability);
    let bound = made.params(&ctx).params()[2].declared_mutability(&ctx);
    assert!(bound.is_some());
}

#[test]
fn a_clause_goes_to_the_parameter_that_may_own_one() {
    let ctx = context();
    let governed = || OriginMutability::Binder(binder(1, "m"));
    let mut decls = vec![
        type_param(0, "T", false),
        value_param(1, "m", Ty::bool()),
        origin_param(2, "o", governed(), false),
    ];
    let clause = conforms(0, "T");
    let imported = import_constraint(&ctx, &clause).expect("imports");
    let mut made = list(&ctx, &decls);
    assert!(made.declare_generator_clause(imported));
    assert!(made.declare_clause(&ctx, imported));
    // The generator's is its last type or value parameter's, and a
    // declaration's its last argument's.
    for owner in [1, 0] {
        (decls[owner].constraints_mut())
            .expect("no origin")
            .push(clause.clone());
    }
    assert_eq!(made, list(&ctx, &decls));
    assert!(!ParamList::new(&ctx).declare_clause(&ctx, imported));
}

#[test]
fn a_list_is_renumbered_extended_and_reowned() {
    let ctx = context();
    let governed = || OriginMutability::Binder(binder(1, "m"));
    let own = vec![
        type_param(0, "T", false),
        value_param(1, "m", Ty::bool()),
        origin_param(2, "o", governed(), false),
        value_param(3, "v", param_type(0, "T")),
    ];
    let mut made = list(&ctx, &own);
    made.number_origins_past(5);
    let numbers: Vec<Option<u32>> = (made.generator().decls.iter())
        .map(|decl| match decl {
            DeclExtra::Origin { origin, .. } => Some(*origin),
            _ => None,
        })
        .collect();
    assert_eq!(numbers, [None, None, Some(7), None]);

    let whole = list(&ctx, &own);
    let mut extended = list(&ctx, &own[..2]);
    extended.extend(list(&ctx, &own[2..]).generator());
    assert_eq!(extended, whole);

    let (reowned, _) = whole.owned_by(&ctx, "g").expect("renames");
    assert_eq!(reowned, list(&ctx, &reown_as_own_parameters(&own, "g").0));
}

/// The parameters of two declarations, a pack and its list among them, become
/// one declaration's by their positions.
#[test]
fn parameters_of_two_declarations_become_one_s() {
    let ctx = context();
    let values = value_list(0, "vs.values", Ty::int());
    let visible = visible_pack(2, "*vs", TyArg::Ty(Ty::int()), &values);
    let mut decls = vec![values, type_param(1, "T", false), visible];
    let mut own = value_param(0, "n", param_type(1, "T"));
    if let ParamDecl::Value { id, .. } = &mut own {
        *id = ParamId::new("g", 0);
    }
    decls.push(own);
    let owned = (list(&ctx, &decls).owned_at(&ctx, "h")).expect("renames");
    let (checked, _) = reown_as_own_parameters(&decls, "h");
    assert_eq!(owned, list(&ctx, &checked));
}

#[test]
fn a_closed_signature_names_its_parameters_by_position() {
    let ctx = context();
    let decls = vec![type_param(0, "T", false)];
    let contract = |decls: &[ParamDecl], func: &Ty| {
        let func = func.as_func().expect("a function").clone();
        mojito_types::types::GenericFuncTy::contract(decls, &func).expect("closes")
    };
    let func = callable(0);
    let body = crate::types::import_type(&ctx, &func).expect("imports");
    let made = list(&ctx, &decls).over(&ctx, body);
    let made = dyn_cast::<GeneratorType>(&ctx, made).expect("a generator");
    let closed = declared_type(&ctx, closed(&ctx, made.clone()));
    let expected = Ty::func_generator(contract(&decls, &func));
    assert_eq!(
        closed,
        crate::types::import_type(&ctx, &expected).expect("imports")
    );
}
