//! Each step of a list under construction gives what the check's step over a
//! list of `ParamDecl`s gives, imported.

use mojito_types::ct::CtValue;
use mojito_types::origin::{CallableEnvironment, OriginParamId};
use mojito_types::param_expr::ParamContext;
use mojito_types::types::{
    CallableDefault, ConstraintOperand, FuncTy, GenericConstraint, OriginMutability, ParamDecl, Ty,
    TyArg, TyKind, reown_generic_signature,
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

/// `decls` with the pack `pack` placed at `at` of them, on both forms.
fn assert_placed(ctx: &Context, decls: &[ParamDecl], at: usize, pack: ParamDecl, bound: &TyArg) {
    let mut ordered = decls.to_vec();
    ordered.insert(at, pack.clone());
    let mut made = list(ctx, &ordered);
    let moved = made
        .place_pack(ctx, at, &pack_trait(ctx, bound))
        .expect("places");
    let mut expected = decls.to_vec();
    let expected_moves = match &pack {
        ParamDecl::Type { .. } => ParamDecl::push_type_pack(&mut expected, pack, bound),
        _ => ParamDecl::insert_value_pack(&mut expected, at, pack),
    };
    assert_eq!(moved, expected_moves);
    assert_eq!(made, list(ctx, &expected));
}

#[test]
fn a_pack_is_placed_after_the_infer_only_parameters() {
    let ctx = context();
    let unbounded = TyArg::pack_trait(Vec::new());
    let element = param_type(0, "T");
    let mut width = value_param(1, "n", Ty::int());
    if let ParamDecl::Value { default, .. } = &mut width {
        *default = Some(
            ParamContext::shared()
                .constant(CtValue::Int(3))
                .expect("a constant"),
        );
    }
    let decls = vec![type_param(0, "T", true), width];
    let values = value_param(2, "*vs", element.clone());
    assert_placed(&ctx, &decls, 2, values, &unbounded);
    let types = type_param(2, "*Ts", false);
    assert_placed(&ctx, &decls, 2, types.clone(), &unbounded);
    assert_placed(&ctx, &[], 0, type_param(0, "*Ts", false), &unbounded);

    // A second pack, whose list goes ahead of the first's.
    let mut two = decls;
    ParamDecl::push_type_pack(&mut two, types, &unbounded);
    let more = value_param(4, "*vs", element);
    assert_placed(&ctx, &two, 4, more, &unbounded);
}

#[test]
fn a_pack_placed_before_others_moves_their_clauses_and_defaults() {
    let ctx = context();
    let mut callable_param = value_param(2, "g", callable(0));
    if let ParamDecl::Value { constraints, .. } = &mut callable_param {
        constraints.push(conforms(0, "T"));
    }
    let mut first = type_param(0, "T", false);
    if let ParamDecl::Type { constraints, .. } = &mut first {
        constraints.extend([conforms(0, "T"), conforms(0, "T")]);
    }
    let pack = value_param(1, "*fs", callable(0));
    let unbounded = TyArg::pack_trait(Vec::new());
    assert_placed(&ctx, &[first, callable_param], 1, pack, &unbounded);
}

#[test]
fn a_type_pack_is_bounded_by_the_trait_a_moved_parameter_holds() {
    let ctx = context();
    let any_trait = Ty::new(TyKind::AnyTrait(vec!["Copyable".to_string()]));
    let bound = value_param(0, "Tr", any_trait);
    let mut pack = type_param(1, "*Ts", false);
    if let ParamDecl::Type { trait_param, .. } = &mut pack {
        *trait_param = Some(binder(0, "Tr"));
    }
    let value = TyArg::expr(bound.reference());
    assert_placed(&ctx, &[bound], 1, pack, &value);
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
fn a_reference_by_spelling_is_bound_as_the_check_binds_it() {
    let ctx = context();
    let mutability = || OriginMutability::Binder(ParamRef::unbound("m"));
    let mut first = value_param(3, "f", callable(4));
    if let ParamDecl::Value {
        callable_default, ..
    } = &mut first
    {
        *callable_default = Some(CallableDefault::Parameter(ParamRef::unbound("g")));
    }
    let mut last = type_param(4, "T", false);
    if let ParamDecl::Type { constraints, .. } = &mut last {
        constraints.push(GenericConstraint::Conforms {
            operand: ConstraintOperand::Param(ParamRef::unbound("T")),
            trait_name: "Hashable".to_string(),
        });
    }
    let decls = vec![
        value_param(0, "m", Ty::bool()),
        origin_param(1, "raw", mutability(), true),
        origin_param(2, "o", mutability(), false),
        first,
        last,
        value_param(5, "g", Ty::int()),
    ];
    let mut made = list(&ctx, &decls);
    assert_eq!(
        made.params(&ctx).params()[2].declared_mutability(&ctx),
        None
    );
    made.bind_names(&ctx).expect("binds");
    let arguments = ParamDecl::argument_decls(&decls);
    let expected: Vec<ParamDecl> = (decls.iter())
        .map(|decl| {
            let scope: &[ParamDecl] = if decl.is_origin() { &decls } else { &arguments };
            decl.bind_references(&[scope])
        })
        .collect();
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
    ParamDecl::generator_clause_constraints(&mut decls)
        .expect("a parameter")
        .push(clause.clone());
    ParamDecl::clause_constraints(&mut decls)
        .expect("an argument")
        .push(clause);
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
    assert_eq!(reowned, list(&ctx, &reown_generic_signature(&own, "g").0));
}

/// The parameters of two declarations, a pack and its list among them, become
/// one declaration's by their positions.
#[test]
fn parameters_of_two_declarations_become_one_s() {
    let ctx = context();
    let mut decls = vec![type_param(0, "T", false)];
    ParamDecl::push_value_pack(&mut decls, value_param(1, "*vs", Ty::int()));
    let mut own = value_param(0, "n", param_type(1, "T"));
    if let ParamDecl::Value { id, .. } = &mut own {
        *id = ParamId::new("g", 0);
    }
    decls.push(own);
    let owned = (list(&ctx, &decls).owned_at(&ctx, "h")).expect("renames");
    let (checked, _) = mojito_types::types::reown_as_own_parameters(&decls, "h");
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
