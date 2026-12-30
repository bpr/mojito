//! Each step of a list under construction gives the list it is meant to.

use super::*;
use crate::kgen::param::PayloadBinder;
use crate::kgen::param::binder::CONTRACT_BINDER_OWNER;
use crate::kgen::param::generator::closed;
use crate::kgen::pog::{
    CallableDefaultKey, CallableDefaultPayload, ConstraintPayload, PayloadOperand,
};
use crate::lit::types::{MetaType, OriginMutSlot, OriginType};
use crate::named_types;
use crate::registered_context;
use crate::samples::{
    binder, function, int, list, list_type, pack, traits, type_read, visible_pack,
};
use crate::types::dyn_cast;

const COPYABLE: &[&str] = &["Copyable"];

fn type_param(ctx: &Context, slot: usize, name: &str) -> Parameter {
    crate::samples::type_param(ctx, &binder("f", slot, name), COPYABLE)
}

fn value_param(slot: usize, name: &str, ty: TypeHandle) -> Parameter {
    Parameter::of_value(&binder("f", slot, name), ty)
}

/// The list `<pack>.values` of the values of a pack of `element`s.
fn value_list(ctx: &Context, slot: usize, name: &str, element: TypeHandle) -> Parameter {
    value_param(slot, name, list_type(ctx, element)).passed(PassingKind::Inferred)
}

/// The list `<pack>.values` of the types of the pack `pack`.
fn type_list(ctx: &Context, slot: usize, name: &str) -> Parameter {
    pack(type_param(ctx, slot, name)).passed(PassingKind::Inferred)
}

/// The type parameter `T` declared at `slot`.
fn t(ctx: &Context, slot: usize) -> TypeHandle {
    type_read(ctx, &binder("f", slot, "T"), COPYABLE)
}

/// `def(T) -> T` over the type parameter `T` declared at `slot`.
fn callable(ctx: &Context, slot: usize) -> TypeHandle {
    function(ctx, &[t(ctx, slot)], t(ctx, slot))
}

fn conforms(ctx: &Context, slot: usize, name: &str) -> ConstraintKey {
    conforms_by(ctx, &binder("f", slot, name))
}

fn conforms_by(ctx: &Context, named: &ParamRef) -> ConstraintKey {
    let clause = ConstraintPayload::Conforms {
        operand: PayloadOperand::Param(PayloadBinder::from_ref(named)),
        trait_name: "Hashable".to_string(),
    };
    ConstraintKey::new(ctx, clause)
}

fn forwarding(ctx: &Context, mut parameter: Parameter, named: &ParamRef) -> Parameter {
    let default = CallableDefaultPayload::Parameter(PayloadBinder::from_ref(named));
    parameter.pog.default = PogDefault::Callable(CallableDefaultKey::new(ctx, default));
    parameter
}

/// `n: Int = 3`.
fn width(ctx: &Context, slot: usize) -> Parameter {
    let mut width = value_param(slot, "n", named_types::int(ctx));
    width.pog.default = PogDefault::Value(int(ctx, 3));
    width
}

fn unbounded(ctx: &Context) -> PayloadTyArg {
    PayloadTyArg::pack_trait(ctx, Vec::new())
}

/// Placing the pack at `at` of `made` gives `expected`, and moves each
/// parameter of a slot in `moves` to the one beside it.
fn assert_placed(
    ctx: &Context,
    (mut made, at): (ParamList, usize),
    bound: &PayloadTyArg,
    (expected, moves): (&ParamList, &[(usize, usize)]),
) {
    let moved = made.place_pack(ctx, at, bound).expect("places");
    let moves: Vec<_> = (moves.iter())
        .map(|(from, to)| (ParamId::new("f", *from), ParamId::new("f", *to)))
        .collect();
    assert_eq!(moved, moves);
    assert_eq!(made, *expected);
}

#[test]
fn a_pack_is_placed_after_the_infer_only_parameters() {
    let ctx = &registered_context();
    let unbounded = unbounded(ctx);
    let element = t(ctx, 0);
    let named = |slot, name| binder("f", slot, name);
    let first = || type_param(ctx, 0, "T").passed(PassingKind::Inferred);
    let types = || type_list(ctx, 1, "Ts.values");
    let visible_types =
        |slot, list: &Parameter| visible_pack(ctx, &named(slot, "*Ts"), unbounded.clone(), list);
    let visible_values = |slot, list: &Parameter| {
        visible_pack(ctx, &named(slot, "*vs"), PayloadTyArg::Ty(element), list)
    };

    let values = value_list(ctx, 1, "vs.values", element);
    let visible = visible_values(3, &values);
    let collected = |slot| pack(value_param(slot, "*vs", element));
    assert_placed(
        ctx,
        (list(ctx, [first(), width(ctx, 1), collected(2)]), 2),
        &unbounded,
        (
            &list(ctx, [first(), values, width(ctx, 2), visible]),
            &[(1, 2), (2, 3)],
        ),
    );

    let two = || {
        let visible = visible_types(3, &types());
        [first(), types(), width(ctx, 2), visible]
    };
    let spelled = |slot| pack(type_param(ctx, slot, "*Ts"));
    assert_placed(
        ctx,
        (list(ctx, [first(), width(ctx, 1), spelled(2)]), 2),
        &unbounded,
        (&list(ctx, two()), &[(1, 2), (2, 1)]),
    );

    let alone = type_list(ctx, 0, "Ts.values");
    let visible = visible_types(1, &alone);
    assert_placed(
        ctx,
        (list(ctx, [spelled(0)]), 0),
        &unbounded,
        (&list(ctx, [alone, visible]), &[]),
    );

    // A second pack, whose list goes after the first's.
    let declared = two().into_iter().chain([collected(4)]);
    let more = value_list(ctx, 2, "vs.values", element);
    let visible = [visible_types(4, &types()), visible_values(5, &more)];
    let expected = [first(), types(), more, width(ctx, 3)];
    assert_placed(
        ctx,
        (list(ctx, declared), 4),
        &unbounded,
        (
            &list(ctx, expected.into_iter().chain(visible)),
            &[(2, 3), (3, 4), (4, 5)],
        ),
    );
}

#[test]
fn a_pack_placed_before_others_moves_their_clauses_and_defaults() {
    let ctx = &registered_context();
    let first = |slot| type_param(ctx, slot, "T");
    let last = |slot, over| value_param(slot, "g", callable(ctx, over));
    let constrained = |parameters: Vec<Parameter>, clauses: [(usize, usize); 3]| {
        let mut made = list(ctx, parameters);
        for (at, over) in clauses {
            made.constrain(at, conforms(ctx, over, "T"));
        }
        made
    };
    let collected = pack(value_param(1, "*fs", callable(ctx, 0)));
    let values = value_list(ctx, 0, "fs.values", callable(ctx, 1));
    let held = PayloadTyArg::Ty(callable(ctx, 1));
    let visible = visible_pack(ctx, &binder("f", 2, "*fs"), held, &values);
    let declared = vec![first(0), collected, last(2, 0)];
    let expected = vec![values, first(1), visible, last(3, 1)];
    assert_placed(
        ctx,
        (constrained(declared, [(0, 0), (0, 0), (2, 0)]), 1),
        &unbounded(ctx),
        (
            &constrained(expected, [(1, 1), (1, 1), (3, 1)]),
            &[(0, 1), (1, 2), (2, 3)],
        ),
    );
}

#[test]
fn a_type_pack_is_bounded_by_the_trait_a_moved_parameter_holds() {
    let ctx = &registered_context();
    let any_trait: TypeHandle = MetaType::get(ctx, traits(ctx, COPYABLE)).into();
    let bounded = |mut pack: Parameter, slot| {
        if let DeclExtra::Type { trait_param, .. } = &mut pack.decl {
            let bound = PayloadBinder::from_ref(&binder("f", slot, "Tr"));
            *trait_param = OptionalBinder::Some(bound);
        }
        pack
    };
    let bound = |slot| value_param(slot, "Tr", any_trait);
    let read = |parameter: &Parameter| PayloadTyArg::Val(parameter.declared().read(ctx));
    let types = bounded(type_list(ctx, 0, "Ts.values"), 1);
    let visible = visible_pack(ctx, &binder("f", 2, "*Ts"), read(&bound(1)), &types);
    let spelled = bounded(pack(type_param(ctx, 1, "*Ts")), 0);
    assert_placed(
        ctx,
        (list(ctx, [bound(0), spelled]), 1),
        &read(&bound(0)),
        (&list(ctx, [types, bound(1), visible]), &[(0, 1), (1, 0)]),
    );
}

#[test]
fn a_moved_callable_default_names_the_moved_parameter() {
    let ctx = &registered_context();
    let int = named_types::int(ctx);
    let later = value_param(2, "h", callable(ctx, 0));
    let mut made = list(
        ctx,
        [
            pack(value_param(0, "*fs", int)),
            value_param(1, "g", int),
            forwarding(ctx, later, &binder("f", 1, "g")),
        ],
    );
    made.place_pack(ctx, 0, &unbounded(ctx)).expect("places");
    let PogDefault::Callable(default) = made.generator().params.pogs[3].default else {
        panic!("a callable default");
    };
    let moved = PayloadBinder::from_ref(&binder("f", 2, "g"));
    assert_eq!(*default.get(ctx), CallableDefaultPayload::Parameter(moved));
}

/// The origin parameter `name` at `slot`, `raw` as an `!lit.origin` or an
/// `Origin` whose `_mlir_origin` is the parameter numbered 1.
fn origin_param(
    ctx: &Context,
    slot: usize,
    name: &str,
    mutable: &ParamRef,
    raw: bool,
) -> Parameter {
    let mutability = OriginMutSlot::of_binder(ctx, &PayloadBinder::from_ref(mutable));
    let number = u32::try_from(slot).expect("small");
    let ty = OriginType::get(ctx, mutability).into();
    let mut parameter = Parameter::of_origin(&binder("f", slot, name), ty, number);
    if let DeclExtra::Origin {
        lit, mlir_origin, ..
    } = &mut parameter.decl
    {
        *lit = raw;
        if !raw {
            *mlir_origin = OptionalNumber::Some(1);
        }
    }
    parameter
}

#[test]
fn a_reference_by_spelling_is_bound_to_the_parameter_it_names() {
    let ctx = &registered_context();
    let declared = |m: ParamRef, g: ParamRef, t: ParamRef| {
        let parameters = [
            value_param(0, "m", named_types::bool(ctx)),
            origin_param(ctx, 1, "raw", &m, true),
            origin_param(ctx, 2, "o", &m, false),
            forwarding(ctx, value_param(3, "f", callable(ctx, 4)), &g),
            type_param(ctx, 4, "T"),
            value_param(5, "g", named_types::int(ctx)),
        ];
        let mut made = list(ctx, parameters);
        made.constrain(4, conforms_by(ctx, &t));
        made
    };
    let unbound = ParamRef::unbound;
    let mut made = declared(unbound("m"), unbound("g"), unbound("T"));
    let mutability = |made: &ParamList| made.params(ctx).params()[2].declared_mutability(ctx);
    assert_eq!(mutability(&made), None);
    made.bind_names(ctx).expect("binds");
    let expected = declared(
        binder("f", 0, "m"),
        binder("f", 5, "g"),
        binder("f", 4, "T"),
    );
    assert_eq!(made, expected);
    assert!(made.params(ctx).params()[0].is_mutability);
    assert!(mutability(&made).is_some());
}

/// `[T, m: Bool, o: Origin[mut=m], v: T]`.
fn origin_list(ctx: &Context) -> [Parameter; 4] {
    [
        type_param(ctx, 0, "T"),
        value_param(1, "m", named_types::bool(ctx)),
        origin_param(ctx, 2, "o", &binder("f", 1, "m"), false),
        value_param(3, "v", t(ctx, 0)),
    ]
}

#[test]
fn a_clause_goes_to_the_parameter_that_may_own_one() {
    let ctx = &registered_context();
    let declared = || origin_list(ctx).into_iter().take(3);
    let clause = conforms(ctx, 0, "T");
    let mut made = list(ctx, declared());
    assert!(made.declare_generator_clause(clause));
    assert!(made.declare_clause(ctx, clause));
    // The generator's is its last type or value parameter's, and a
    // declaration's its last argument's.
    let mut expected = list(ctx, declared());
    expected.constrain(1, clause);
    expected.constrain(0, clause);
    assert_eq!(made, expected);
    assert!(!ParamList::new(ctx).declare_clause(ctx, clause));
}

#[test]
fn a_list_is_renumbered_extended_and_reowned() {
    let ctx = &registered_context();
    let whole = || list(ctx, origin_list(ctx));
    let mut made = whole();
    made.number_origins_past(5);
    let numbers: Vec<Option<u32>> = (made.generator().decls.iter())
        .map(|decl| match decl {
            DeclExtra::Origin { origin, .. } => Some(*origin),
            _ => None,
        })
        .collect();
    assert_eq!(numbers, [None, None, Some(7), None]);

    let mut extended = list(ctx, origin_list(ctx).into_iter().take(2));
    extended.extend(list(ctx, origin_list(ctx).into_iter().skip(2)).generator());
    assert_eq!(extended, whole());

    let (reowned, _) = whole().owned_by(ctx, "g").expect("renames");
    let owned = |slot, name| binder("g", slot, name);
    let mutability = PayloadBinder::from_ref(&owned(1, "m"));
    let mutability = OriginMutSlot::of_binder(ctx, &mutability);
    let mut o = Parameter::of_origin(&owned(2, "o"), OriginType::get(ctx, mutability).into(), 2);
    if let DeclExtra::Origin { mlir_origin, .. } = &mut o.decl {
        *mlir_origin = OptionalNumber::Some(1);
    }
    let expected = [
        crate::samples::type_param(ctx, &owned(0, "T"), COPYABLE),
        Parameter::of_value(&owned(1, "m"), named_types::bool(ctx)),
        o,
        Parameter::of_value(&owned(3, "v"), type_read(ctx, &owned(0, "T"), COPYABLE)),
    ];
    assert_eq!(reowned, list(ctx, expected));
}

/// The parameters of two declarations, a pack and its list among them, become
/// one declaration's by their positions.
#[test]
fn parameters_of_two_declarations_become_one_s() {
    let ctx = &registered_context();
    let int = named_types::int(ctx);
    // `[vs.values, T, *vs: Int, n: T]`, each parameter declared by the binder
    // of its place.
    let declared = |named: [ParamRef; 4]| {
        let [values, t, visible, n] = named;
        let element = type_read(ctx, &t, COPYABLE);
        let values =
            Parameter::of_value(&values, list_type(ctx, int)).passed(PassingKind::Inferred);
        let visible = visible_pack(ctx, &visible, PayloadTyArg::Ty(int), &values);
        let t = crate::samples::type_param(ctx, &t, COPYABLE);
        list(ctx, [values, t, visible, Parameter::of_value(&n, element)])
    };
    let names = ["vs.values", "T", "*vs", "n"];
    let two = [("f", 0), ("f", 1), ("f", 2), ("g", 0)];
    let two = std::array::from_fn(|at| binder(two[at].0, two[at].1, names[at]));
    let owned = declared(two).owned_at(ctx, "h").expect("renames");
    let one = std::array::from_fn(|at| binder("h", at, names[at]));
    assert_eq!(owned, declared(one));
}

#[test]
fn a_closed_signature_names_its_parameters_by_position() {
    let ctx = &registered_context();
    let generic = |owner| {
        let own = binder(owner, 0, "T");
        let element = type_read(ctx, &own, COPYABLE);
        let declared = crate::samples::type_param(ctx, &own, COPYABLE);
        list(ctx, [declared]).over(ctx, function(ctx, &[element], element))
    };
    let made = dyn_cast::<GeneratorType>(ctx, generic("f")).expect("a generator");
    let closed = declared_type(ctx, closed(ctx, made.clone()));
    assert_eq!(closed, generic(CONTRACT_BINDER_OWNER));
}
