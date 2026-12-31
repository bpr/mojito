//! What a declared parameter and a parameter list answer.

use mojito_ast::lang_items::LangItem;

use super::*;
use crate::kgen::param_list::Parameter;
use crate::kgen::pog::{ConstraintPayload, PassingKind, PayloadOperand};
use crate::lit::origin::{binder_origin, static_at};
use crate::lit::types::{OriginMutSlot, OriginType};
use crate::samples::{
    applied, binder, function, held, int, list, list_type, origin, origin_argument, origin_param,
    pack, read, type_param, type_read, visible_pack,
};
use crate::{named_types, registered_context};

fn id(slot: usize) -> ParamId {
    ParamId::new("S", slot)
}

fn value_param(slot: usize, name: &str, ty: TypeHandle) -> Parameter {
    Parameter::of_value(&binder("S", slot, name), ty)
}

fn thin_function(ctx: &Context) -> TypeHandle {
    function(ctx, &[], named_types::int(ctx))
}

/// `S[m: Bool, T: AnyType, o: Origin[mut=m], n: Int]`.
fn origin_list(ctx: &Context) -> Vec<Parameter> {
    vec![
        value_param(0, "m", named_types::bool(ctx)),
        type_param(ctx, &binder("S", 1, "T"), &[]),
        origin_param(ctx, &binder("S", 2, "o"), own_mutability(ctx)),
        value_param(3, "n", named_types::int(ctx)),
    ]
}

/// `m` of [`origin_list`], the mutability of its `o`.
fn own_mutability(ctx: &Context) -> OriginMutSlot {
    OriginMutSlot::of_binder(ctx, &PayloadBinder::from_ref(&binder("S", 0, "m")))
}

/// `[*Ts: AnyType]`.
fn type_pack(ctx: &Context) -> Vec<Parameter> {
    let types = type_param(ctx, &binder("S", 0, "Ts.values"), &[]);
    let types = pack(types).passed(PassingKind::Inferred);
    let any = PayloadTyArg::pack_trait(ctx, vec!["AnyType".to_string()]);
    let visible = visible_pack(ctx, &binder("S", 1, "Ts"), any, &types);
    vec![types, visible]
}

/// `[T, *vs: element]`.
fn value_pack(ctx: &Context, element: TypeHandle) -> Vec<Parameter> {
    let values = value_param(0, "vs.values", list_type(ctx, element)).passed(PassingKind::Inferred);
    let held = PayloadTyArg::Ty(element);
    let visible = visible_pack(ctx, &binder("S", 2, "vs"), held, &values);
    vec![values, type_param(ctx, &binder("S", 1, "T"), &[]), visible]
}

fn generator(ctx: &Context, parameters: Vec<Parameter>) -> GeneratorType {
    list(ctx, parameters).generator().clone()
}

/// The places in `params` of the parameters `picked` holds.
fn places(params: &DeclaredParams<'_>, picked: &DeclaredParams<'_>) -> Vec<usize> {
    let place = |param: &DeclaredParam<'_>| {
        let found = (params.params().iter()).position(|other| other.id() == param.id());
        found.expect("a parameter of the list")
    };
    picked.params().iter().map(place).collect()
}

#[test]
fn a_parameter_answers_what_it_is() {
    let ctx = &registered_context();
    let raw = {
        let mutable = OriginMutSlot::Known(true);
        let mut raw = origin_param(ctx, &binder("S", 2, "r"), mutable);
        if let DeclExtra::Origin { lit, .. } = &mut raw.decl {
            *lit = true;
        }
        raw
    };
    let callable_and_pack = vec![
        value_param(0, "f", thin_function(ctx)),
        pack(type_param(ctx, &binder("S", 1, "Ts"), &[])),
        raw,
    ];
    // Whether each is an origin, an origin's mutability, an argument, a
    // callable, a pack, and a raw origin.
    let cases = [
        (
            origin_list(ctx),
            vec![
                [false, true, false, false, false, false],
                [false, false, true, false, false, false],
                [true, false, false, false, false, false],
                [false, false, true, false, false, false],
            ],
        ),
        (
            callable_and_pack,
            vec![
                [false, false, true, true, false, false],
                [false, false, true, false, true, false],
                [true, false, false, false, false, true],
            ],
        ),
    ];
    for (parameters, expected) in cases {
        let generator = generator(ctx, parameters);
        let declared = DeclaredParams::new(ctx, &generator);
        let answers = |param: &DeclaredParam<'_>| {
            [
                param.is_origin(),
                param.is_mutability,
                param.is_argument(),
                param.is_callable(ctx),
                param.is_variadic(),
                param.is_raw_origin(),
            ]
        };
        let answers: Vec<_> = declared.params().iter().map(answers).collect();
        assert_eq!(answers, expected);
        for param in declared.params().iter().filter(|param| param.is_value()) {
            let unsolved = UnknownAttr::get(ctx, param.input);
            assert_eq!(param.unsolved(ctx), PayloadTyArg::Val(unsolved));
        }
    }
}

/// A whole application, one without the origin, one a call spells, and one
/// with neither give each parameter its argument.
#[test]
fn an_application_is_aligned() {
    let ctx = &registered_context();
    let generator = generator(ctx, origin_list(ctx));
    let declared = DeclaredParams::new(ctx, &generator);
    let whole = [
        PayloadTyArg::Val(held(ctx, PayloadValue::Bool(true))),
        PayloadTyArg::Ty(named_types::int(ctx)),
        origin_argument(ctx, static_at(ctx, false)),
        PayloadTyArg::Val(int(ctx, 3)),
    ];
    for kept in [vec![0, 1, 2, 3], vec![0, 1, 3], vec![1, 2, 3], vec![1, 3]] {
        let arguments: Vec<_> = kept.iter().map(|index| whole[*index].clone()).collect();
        let built: Vec<_> = declared
            .aligned(&arguments)
            .into_iter()
            .map(|(param, argument)| (param.id().1, argument.clone()))
            .collect();
        let expected: Vec<_> = (kept.iter())
            .map(|index| (*index as u64, whole[*index].clone()))
            .collect();
        assert_eq!(built, expected, "{kept:?}");
        for index in 0..=whole.len() {
            let source = declared.source_argument(ctx, &arguments, index);
            assert_eq!(source, arguments.get(index), "{kept:?} {index}");
        }
    }
}

/// An instance binds every parameter, its origin's own mutability left open
/// binds nothing, and an application that is no instance has no bindings.
#[test]
fn an_instance_binds_its_parameters() {
    let ctx = &registered_context();
    let generator = generator(ctx, origin_list(ctx));
    let declared = DeclaredParams::new(ctx, &generator);
    let int_type = named_types::int(ctx);
    let own = PayloadTyArg::Val(read(ctx, &binder("S", 0, "m"), named_types::bool(ctx)));
    let n = PayloadTyArg::Val(read(ctx, &binder("S", 3, "n"), int_type));
    let bound = |mutability: PayloadTyArg, arguments: &[PayloadTyArg]| -> Option<TypeHandle> {
        let arguments: Vec<_> = std::iter::once(mutability)
            .chain(arguments.iter().cloned())
            .collect();
        let evaluator = declared.instance(ctx, &arguments)?;
        let named = vec![
            own.clone(),
            origin_argument(ctx, origin(ctx, &binder("S", 2, "o"))),
            n.clone(),
        ];
        let read = applied(ctx, "R", named);
        Some(evaluator.rebound_type(ctx, read).expect("replaces"))
    };
    let three = PayloadTyArg::Val(int(ctx, 3));
    let ty = PayloadTyArg::Ty(int_type);
    let storage = origin_argument(ctx, static_at(ctx, false));
    let known = PayloadTyArg::Val(held(ctx, PayloadValue::Bool(true)));
    let arguments = [ty.clone(), storage.clone(), three.clone()];
    for mutability in [known.clone(), own.clone()] {
        let expected = vec![mutability.clone(), storage.clone(), three.clone()];
        let expected = applied(ctx, "R", expected);
        assert_eq!(bound(mutability, &arguments), Some(expected));
    }
    assert_eq!(bound(known.clone(), &[ty.clone(), three]), None);
    assert_eq!(bound(known, &[ty, storage, n.clone()]), None);
}

/// A bracket binds a parameter by what its list says of it: an origin is no
/// pack, and a keyword-only parameter is not told apart.
#[test]
fn a_bracket_binds_the_arguments_parameters() {
    let ctx = &registered_context();
    let int = named_types::int(ctx);
    let mut keywords = origin_list(ctx);
    keywords.push(value_param(4, "k", int).passed(PassingKind::Kw));
    // The first parameter it binds, whether each is infer-only and a pack, and
    // each one's position among the arguments.
    let cases = [
        (
            keywords,
            Some(0),
            vec![(false, false); 5],
            vec![None, Some(0), None, Some(1), Some(2)],
        ),
        (
            vec![pack(type_param(ctx, &binder("S", 1, "Ts"), &[]))],
            Some(1),
            vec![(false, true)],
            vec![Some(0)],
        ),
        (
            type_pack(ctx),
            Some(1),
            vec![(true, true), (false, true)],
            vec![Some(0), Some(1)],
        ),
        (
            value_pack(ctx, int),
            Some(1),
            vec![(true, false), (false, false), (false, true)],
            vec![Some(0), Some(1), Some(2)],
        ),
    ];
    for (parameters, unbound, passing, positions) in cases {
        let generator = generator(ctx, parameters);
        let declared = DeclaredParams::new(ctx, &generator);
        let first = declared.first_unbound().map(DeclaredParam::param_id);
        assert_eq!(first, unbound.map(id));
        for (index, param) in declared.params().iter().enumerate() {
            let name = param.keyword();
            let answers = (param.infer_only(), CompileTimeParam::variadic(param));
            assert_eq!(answers, passing[index], "{name}");
            assert!(!param.keyword_only(), "{name}");
            let position = declared.argument_position(index);
            assert_eq!(position, positions[index], "{name}");
            if param.is_origin() {
                let governing = declared.governing_mutability(ctx, param);
                let governing = governing.map(DeclaredParam::param_id);
                assert_eq!(governing, Some(id(0)), "{name}");
            }
        }
    }
}

/// What a list's views pick, by their places in it.
struct Views {
    argument: Vec<usize>,
    instance: Vec<usize>,
    mutability: Vec<usize>,
    sole_type_pack: Option<usize>,
}

/// Each view of a list, a parameter's reference, a pack's value, and `Self`'s
/// arguments.
#[test]
fn a_list_answers_its_views() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let visible = |item: LangItem| PayloadValue::Struct {
        name: item.linked().to_string(),
        fields: Vec::new(),
    };
    let type_own = |slot, name| PayloadTyArg::Ty(type_read(ctx, &binder("S", slot, name), &[]));
    let value_own = |slot, name, ty| PayloadTyArg::Val(read(ctx, &binder("S", slot, name), ty));
    let pack_own = |item| PayloadTyArg::Val(held(ctx, visible(item)));
    let own_type = OriginType::get(ctx, own_mutability(ctx));
    let cases = [
        (
            origin_list(ctx),
            Views {
                argument: vec![1, 3],
                instance: vec![0, 1, 3],
                mutability: vec![0],
                sole_type_pack: None,
            },
            vec![
                value_own(0, "m", named_types::bool(ctx)),
                type_own(1, "T"),
                PayloadTyArg::origin(
                    ctx,
                    binder_origin(ctx, &binder("S", 2, "o"), own_type.into()),
                    own_mutability(ctx),
                ),
                value_own(3, "n", int_type),
            ],
            None,
        ),
        (
            type_pack(ctx),
            Views {
                argument: vec![0, 1],
                instance: vec![0, 1],
                mutability: Vec::new(),
                sole_type_pack: Some(0),
            },
            vec![type_own(0, "*Ts"), pack_own(LangItem::TypeList)],
            Some((1, LangItem::TypeList)),
        ),
        (
            value_pack(ctx, int_type),
            Views {
                argument: vec![0, 1, 2],
                instance: vec![0, 1, 2],
                mutability: Vec::new(),
                sole_type_pack: None,
            },
            vec![
                value_own(0, "vs.values", list_type(ctx, int_type)),
                type_own(1, "T"),
                pack_own(LangItem::ParameterList),
            ],
            Some((2, LangItem::ParameterList)),
        ),
    ];
    for (parameters, views, own, pack) in cases {
        let count = parameters.len();
        let generator = generator(ctx, parameters);
        let declared = DeclaredParams::new(ctx, &generator);
        assert_eq!(places(&declared, &declared.argument_view()), views.argument);
        assert_eq!(places(&declared, &declared.instance_view()), views.instance);
        let past: Vec<_> = (1..count).collect();
        assert_eq!(places(&declared, &declared.clone().past(1)), past);
        let place = |param: &DeclaredParam<'_>| usize::try_from(param.id().1).expect("small");
        let mutability: Vec<_> = declared.mutability_params().map(place).collect();
        assert_eq!(mutability, views.mutability);
        assert_eq!(
            declared.sole_type_pack(ctx).map(place),
            views.sole_type_pack
        );
        assert_eq!(declared.restated_by(&declared), count);
        assert_eq!(declared.restated_by(&declared.clone().past(1)), 0);
        assert_eq!(declared.own_arguments(ctx), own);
        let viewed: Vec<_> = views.argument.iter().map(|at| own[*at].clone()).collect();
        assert_eq!(declared.whole_view(&own), viewed);
        for (at, param) in declared.params().iter().enumerate() {
            let name = param.keyword();
            let reference = param.reference();
            assert_eq!(reference.id, id(at), "{name}");
            // A type pack's list is used as its spread.
            let spelled = if param.is_type_pack() { "*Ts" } else { name };
            assert_eq!(&*reference.name, spelled);
            // The list is declared first, and its pack names it.
            assert_eq!(param.is_pack_list(), pack.is_some() && at == 0, "{name}");
            let value = pack.filter(|(visible, _)| *visible == at);
            let value = value.map(|(_, item)| visible(item));
            assert_eq!(
                param.pack_value(ctx),
                value.map(|value| held(ctx, value)),
                "{name}"
            );
            let list_pack = declared.list_pack(ctx, param).map(place);
            let expected = pack.filter(|_| at == 0).map(|(visible, _)| visible);
            assert_eq!(list_pack, expected, "{name}");
            if param.is_mutability {
                let governed = declared.governed_origin_position(ctx, param);
                assert_eq!(governed, Some(2), "{name}");
            }
        }
    }
}

/// A parameter is found by its identity, and a type pack's list by the name of
/// its pack with or without the `*`.
#[test]
fn a_parameter_is_found_by_its_id_and_a_type_pack_by_its_name() {
    let ctx = &registered_context();
    let values = value_pack(ctx, named_types::int(ctx));
    for (parameters, types) in [
        (origin_list(ctx), None),
        (type_pack(ctx), Some(id(0))),
        (values, None),
    ] {
        let generator = generator(ctx, parameters);
        let declared = DeclaredParams::new(ctx, &generator);
        for (slot, param) in declared.params().iter().enumerate() {
            let found = declared.declaring(&id(slot)).map(DeclaredParam::param_id);
            assert_eq!(found, Some(id(slot)));
            assert!(param.has_id(&id(slot)));
            assert!(!param.has_id(&ParamId::new("R", slot)));
            // A type pack's list is read by its pack's name.
            let name = param.pog.name.as_str();
            let spelled = types
                .as_ref()
                .map_or(name, |_| name.trim_end_matches(".values"));
            assert_eq!(param.read_name(), spelled);
        }
        assert!(declared.declaring(&id(9)).is_none());
        let list = |name| {
            let list = declared.type_pack_list(ctx, name);
            list.map(DeclaredParam::param_id)
        };
        assert_eq!(list("Ts"), types);
        assert_eq!(list("*Ts"), types);
        assert_eq!(list("vs"), None);
        assert_eq!(list("T"), None);
    }
}

/// A value pack's values have its element's type, which its visible parameter
/// answers. Its list is one value, and a type pack, a type, and an origin bind
/// none.
#[test]
fn a_parameter_answers_the_type_of_each_value_it_binds() {
    let ctx = &registered_context();
    let [int, bool] = [named_types::int(ctx), named_types::bool(ctx)];
    let function = thin_function(ctx);
    let [ints, functions] = [int, function].map(|element| list_type(ctx, element));
    for (parameters, expected) in [
        (origin_list(ctx), vec![Some(bool), None, None, Some(int)]),
        (type_pack(ctx), vec![None, None]),
        (value_pack(ctx, int), vec![Some(ints), None, Some(int)]),
        (
            value_pack(ctx, function),
            vec![Some(functions), None, Some(function)],
        ),
    ] {
        let generator = generator(ctx, parameters);
        let declared = DeclaredParams::new(ctx, &generator);
        for (param, element) in declared.params().iter().zip(expected) {
            let name = param.keyword();
            assert_eq!(param.element_type(ctx), element, "{name}");
            let takes = param.takes_function(ctx);
            assert_eq!(takes, element == Some(function), "{name}");
        }
    }
}

/// Only a type parameter has bounds, and each `where` clause is the
/// parameter's that carries it.
#[test]
fn a_parameter_answers_its_bounds_and_its_clauses() {
    let ctx = &registered_context();
    let mut parameters = origin_list(ctx);
    let t = binder("S", 1, "T");
    parameters[1] = type_param(ctx, &t, &["Copyable"]);
    let mut list = list(ctx, parameters);
    let clause = ConstraintPayload::Conforms {
        operand: PayloadOperand::Param(PayloadBinder::from_ref(&t)),
        trait_name: "Movable".to_string(),
    };
    list.constrain(3, ConstraintKey::new(ctx, clause));
    let declared = list.params(ctx);
    let bounds: Vec<_> = (declared.params().iter())
        .map(|param| param.bounds(ctx))
        .collect();
    let copyable = Some(vec!["Copyable".to_string()]);
    assert_eq!(bounds, [None, copyable, None, None]);
    let clauses: Vec<_> = (declared.params().iter())
        .map(|param| param.clauses().count())
        .collect();
    assert_eq!(clauses, [0, 0, 0, 1]);
}

/// An origin parameter's type names its `mut=` parameter whether or not the
/// list declares it, as a method's own list does not declare its struct's. The
/// value it takes has the mutability its origin decides.
#[test]
fn an_origin_parameter_answers_its_mutability_and_the_type_of_its_value() {
    let ctx = &registered_context();
    let whole = generator(ctx, origin_list(ctx));
    let alone = generator(ctx, origin_list(ctx).split_off(2));
    let origins = [static_at(ctx, false), origin(ctx, &binder("S", 2, "o"))];
    for generator in [&whole, &alone] {
        let declared = DeclaredParams::new(ctx, generator);
        let origin = declared
            .declaring(&ParamId::new("S", 2))
            .expect("`o` is declared");
        let binder = origin.mutability_binder(ctx).expect("`mut=m` names `m`");
        assert_eq!((binder.owner.as_str(), binder.slot), ("S", 0));
        let taken = |bound| {
            let ty = origin.origin_argument_type(ctx, bound);
            let ty = ty.expect("an origin parameter takes an origin");
            let taken = dyn_cast::<StructType>(ctx, ty).expect("an `Origin`");
            match taken.args.as_slice() {
                [
                    PayloadTyArg::Val(mutability),
                    PayloadTyArg::Origin(origin),
                    ..,
                ] => (*mutability, *origin),
                _ => panic!("`Origin` has a mutability and an origin"),
            }
        };
        let immutable = held(ctx, PayloadValue::Bool(false));
        assert_eq!(taken(origins[0]), (immutable, origins[0]));
        let (open, _) = taken(origins[1]);
        assert_eq!(read_binder(ctx, open), Some(binder));
        for param in declared.params().iter().filter(|param| !param.is_origin()) {
            assert!(param.mutability_binder(ctx).is_none());
            assert_eq!(param.origin_argument_type(ctx, origins[0]), None);
        }
    }
}

/// A parameter with another's type or name keeps its own identity.
#[test]
fn a_parameter_is_restated_with_another_type_or_name() {
    let ctx = &registered_context();
    let generator = generator(ctx, type_pack(ctx));
    let declared = DeclaredParams::new(ctx, &generator);
    let [list, visible] = declared.params() else {
        panic!("a pack is two parameters");
    };
    let int = named_types::int(ctx);
    let typed = visible.with_input(int);
    assert_eq!((typed.input, typed.param_id()), (int, visible.param_id()));
    let spelled = list.spelled_as(visible);
    assert_eq!(spelled.keyword(), "Ts");
    assert_eq!((spelled.input, spelled.param_id()), (list.input, id(0)));
}
