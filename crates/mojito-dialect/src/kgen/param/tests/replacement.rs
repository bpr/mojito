//! Parameters replaced by what is bound to them. What a binding gives over
//! each sample is recorded in `replacement/*.txt`.

use std::fmt::Write as _;

use pliron::builtin::types::FP64Type;

use super::super::lane::CtLane;
use super::*;
use crate::kgen::param::ParamKey;
use crate::kgen::param::attrs::{ParamIndexRefAttr, ParamListAttr, UnknownAttr};
use crate::kgen::param::binder::{CONTRACT_BINDER_OWNER, ParamId, signature_owner};
use crate::kgen::param::domain::BoolDomain;
use crate::kgen::parameter_evaluator::{ParameterEvaluator, parameter_references};
use crate::kgen::parameter_replacer::{ParameterReplacer, Replacing};
use crate::kgen::pog::{CallableDefaultKey, CallableDefaultPayload, DeclExtra};
use crate::kgen::types::{StringType, VariantType};
use crate::lit::application::{simd, vector};
use crate::lit::origin::{
    PayloadIndex, PayloadSeg, mut_cast, self_origin, static_at, step, union, untracked,
};
use crate::lit::types::{MetaType, OriginMutSlot, RefPackType, RefType};
use crate::mojito::{RuntimePackType, VariadicPackType};
use crate::samples::{
    Sample, length_of, list_type, origin, origin_argument, origin_binder, origin_param, own_origin,
    shown, traits,
};
use crate::types::{PayloadAddressSpace, PayloadDtype};

struct Nothing;

impl ParameterReplacer for Nothing {}

/// `values` bound, each to the parameter of its owner and slot.
fn bound(values: &[((&str, u64), ParamKey)]) -> ParameterEvaluator<'static> {
    let mut bound = ParameterEvaluator::new();
    for ((owner, slot), value) in values {
        bound.set_decl_binding(owner, *slot, *value);
    }
    bound
}

fn shape(ctx: &Context, ty: TypeHandle) -> ParamKey {
    type_value::type_shape(ctx, ty, TypeType::get(ctx).into())
}

fn index_ref(ctx: &Context, depth: u32, index: u32) -> ParamKey {
    ParamIndexRefAttr::get(ctx, depth, index, named_types::int(ctx))
}

fn param(ctx: &Context, owner: &str, slot: usize, name: &str, ty: TypeHandle) -> ParamKey {
    read(ctx, &binder(owner, slot, name), ty)
}

fn value_param(ctx: &Context, owner: &str, slot: usize, name: &str) -> Parameter {
    Parameter::of_value(&binder(owner, slot, name), named_types::int(ctx))
}

/// `referent` over `origin` as mutable as `slot`.
fn reference(ctx: &Context, origin: ParamKey, slot: OriginMutSlot) -> TypeHandle {
    let space = PayloadAddressSpace::GENERIC;
    samples::reference(ctx, named_types::int(ctx), origin, slot, space)
}

fn int_and_bool(ctx: &Context) -> ParamKey {
    list::type_list(ctx, &[named_types::int(ctx), named_types::bool(ctx)])
}

#[test]
fn a_walk_that_replaces_nothing_gives_back_each_handle() {
    let mut ctx = registered_context();
    let params = samples::params(&mut ctx);
    let types = samples::every_type(&mut ctx);
    let origins = samples::origins(&mut ctx);
    let mut walk = Replacing::new(&ctx, &Nothing);
    for Sample { node, spelling } in params {
        assert_eq!(walk.param(node), Ok(node), "{spelling}");
    }
    for Sample { node, spelling } in types {
        assert_eq!(walk.ty(node), Ok(node), "{spelling}");
    }
    for Sample { node, spelling } in origins {
        assert_eq!(walk.param(node), Ok(node), "{spelling}");
    }
    let foreign = FP64Type::get(&ctx).into();
    assert!(matches!(walk.ty(foreign), Err(ParamError::Unsupported(_))));
}

/// Each sample at a closed and at an open value of every parameter it names,
/// and at a signature's slots.
#[test]
fn samples_are_replaced() {
    let mut ctx = registered_context();
    let params = samples::params(&mut ctx);
    let types = samples::types(&mut ctx);
    let functions = samples::functions(&mut ctx);
    let ctx = &ctx;
    let int_type = named_types::int(ctx);
    let any: TypeHandle = TypeType::get(ctx).into();
    let ints = ParamListAttr::constant(ctx, &[int(ctx, 1), int(ctx, 2)], int_type);
    let closed = bound(&[
        (("f", 0), int(ctx, 1)),
        (("f", 1), int(ctx, 3)),
        (("f", 2), shape(ctx, named_types::bool(ctx))),
        (("f", 3), int_and_bool(ctx)),
        (("f", 4), ints),
        (("f", 5), param(ctx, "v", 5, "w", plain(ctx, "L"))),
        (("g", 0), int(ctx, 7)),
    ]);
    let open = bound(&[
        (("f", 0), param(ctx, "v", 0, "j", int_type)),
        (("f", 1), index_ref(ctx, 0, 0)),
        (("f", 2), param(ctx, "v", 2, "U", any)),
        (("f", 3), param(ctx, "v", 3, "Us", list_type(ctx, any))),
    ]);
    let mut slots = ParameterEvaluator::new();
    slots.append_index_binding(vec![Some(int(ctx, 8)), Some(int(ctx, 9))]);
    let mut inner = ParameterEvaluator::new();
    inner.append_index_binding(vec![Some(int(ctx, 8)), Some(int(ctx, 9))]);
    inner.append_index_binding(vec![Some(index_ref(ctx, 0, 0))]);
    let mut text = String::new();
    for Sample { node, spelling } in params {
        writeln!(text, "{spelling}").expect("writes");
        for (name, bound) in [
            ("closed", &closed),
            ("open", &open),
            ("slots", &slots),
            ("inner slots", &inner),
        ] {
            let replaced = bound.rebound_param(ctx, node);
            if replaced != Ok(node) {
                writeln!(text, "  {name}: {}", shown(ctx, &replaced)).expect("writes");
            }
        }
    }
    let of_types = bound(&[
        (("f", 0), int(ctx, 1)),
        (("f", 1), DTypeConstantAttr::get(ctx, Dtype::Int8)),
        (("f", 2), ParamKey::index(ctx, 4)),
        (("f", 3), ParamKey::boolean(ctx, true)),
        (("g", 0), shape(ctx, int_type)),
        (("g", 9), ParamKey::boolean(ctx, false)),
    ]);
    for Sample { node, spelling } in types.into_iter().chain(functions) {
        match of_types.rebound_type(ctx, node) {
            Ok(replaced) if replaced == node => {}
            Ok(replaced) => {
                writeln!(text, "{spelling}\n  bound: {}", source(ctx, replaced)).expect("writes");
            }
            Err(error) => writeln!(text, "{spelling}\n  error: {error}").expect("writes"),
        }
    }
    expect_file!["replacement/samples.txt"].assert_eq(&text);
}

/// A value bound inside a tabulation is raised past the tabulation's index.
#[test]
fn a_value_bound_in_a_tabulation_is_raised() {
    let ctx = &registered_context();
    let n = param(ctx, "f", 0, "n", named_types::int(ctx));
    let sum = |outer| infix(ctx, InfixOp::Add, outer, index_ref(ctx, 0, 0));
    let tabulated = |element| ParamListTabulateAttr::get(ctx, n, element, None).expect("a list");
    let nested = tabulated(sum(index_ref(ctx, 1, 0)));
    for (value, raised) in [
        (int(ctx, 2), int(ctx, 2)),
        (index_ref(ctx, 0, 0), index_ref(ctx, 1, 0)),
        (index_ref(ctx, 1, 3), index_ref(ctx, 2, 3)),
    ] {
        let mut bound = ParameterEvaluator::new();
        bound.append_index_binding(vec![Some(value)]);
        let replaced = bound.rebound_param(ctx, nested);
        assert_eq!(replaced, Ok(tabulated(sum(raised))));
    }
}

/// A value is typed by the parameter it is bound to: each value at each type,
/// or why it is no value of it.
#[test]
fn a_bound_value_is_typed_by_its_parameter() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let any: TypeHandle = TypeType::get(ctx).into();
    let copyable = traits(ctx, &["Copyable"]);
    let one = || PayloadTyArg::Ty(int_type);
    let types = [
        int_type,
        named_types::uint(ctx),
        named_types::float64(ctx),
        named_types::bool(ctx),
        simd(ctx, Dtype::Float32, 4),
        named_types::int_literal(ctx, &3_i64.into()),
        named_types::dtype(ctx),
        named_types::simd_length(ctx),
        StringType::get(ctx).into(),
        plain(ctx, LangItem::String.linked()),
        applied(ctx, LangItem::List.linked(), vec![one()]),
        applied(ctx, LangItem::Tuple.linked(), vec![one(), one()]),
        plain(ctx, "L"),
        any,
        copyable,
        MetaType::get(ctx, copyable).into(),
        list_type(ctx, any),
        list_type(ctx, copyable),
        list_type(ctx, int_type),
        function(ctx, &[int_type], int_type),
        VariantType::get(ctx, vec![int_type]).into(),
    ];
    let literal = |value: i64| ParamKey::int_literal(ctx, &value.into());
    let lane = ParamKey::vector(ctx, Dtype::Float32, &vec![CtLane::Float(1f64.to_bits()); 4]);
    let symbol = PayloadValue::FuncSymbol {
        symbol: "twice".to_string(),
        arguments: Vec::new(),
    };
    let traits = PayloadValue::Trait(vec!["Copyable".to_string()]);
    let values = [
        int(ctx, 3),
        literal(3),
        literal(-1),
        ParamKey::float_literal(ctx, &FloatLiteral::from(2.5)),
        ParamKey::boolean(ctx, true),
        ParamKey::string_literal(ctx, "a"),
        ParamKey::kgen_string(ctx, "a"),
        domain::dtype_constant(ctx, Dtype::Int8),
        domain::length_constant(ctx, 4),
        lane,
        int_and_bool(ctx),
        StructAttr::get(ctx, vec![literal(1), literal(2)]),
        list::value_list(ctx, vec![int(ctx, 1)], int_type).expect("a list"),
        held(ctx, PayloadValue::Type(int_type)),
        held(ctx, traits),
        held(ctx, symbol),
        ParamKey::none(ctx),
        param(ctx, "v", 0, "n", int_type),
        param(ctx, "v", 1, "T", any),
        param(ctx, "v", 2, "Ts", list_type(ctx, any)),
    ];
    let mut text = String::new();
    for ty in types {
        writeln!(text, "# {}", source(ctx, ty)).expect("writes");
        let reference = param(ctx, "d", 0, "d", ty);
        for value in &values {
            let typed = bound(&[(("d", 0), *value)]).rebound_param(ctx, reference);
            writeln!(text, "{} = {}", source(ctx, *value), shown(ctx, &typed)).expect("writes");
        }
    }
    expect_file!["replacement/typed.txt"].assert_eq(&text);
}

/// The generators the tests bind: `Add[a, b] = a // b + 1`, one whose body is
/// a type naming a type and an origin parameter, a generic function's symbol,
/// a member read unapplied, and a parameter of a generator's type.
fn generators(ctx: &Context) -> Vec<ParamKey> {
    let int_type = named_types::int(ctx);
    let [a, b] = [(0, "a"), (1, "b")].map(|(slot, name)| param(ctx, "Add", slot, name, int_type));
    let quotient = infix(ctx, InfixOp::FloorDiv, a, b);
    let body = infix(ctx, InfixOp::Add, quotient, int(ctx, 1));
    let declared = [(0, "a"), (1, "b")].map(|(slot, name)| value_param(ctx, "Add", slot, name));
    let declared = list(ctx, declared);
    let add = generator::generator_constant(ctx, declared.generator(), body);

    let t = binder("View", 0, "T");
    let own = type_read(ctx, &t, &["Copyable"]);
    let mut o = origin_param(ctx, &binder("View", 1, "o"), OriginMutSlot::Known(false));
    if let DeclExtra::Origin { lit, .. } = &mut o.decl {
        *lit = true;
    }
    let of_view = list(ctx, [type_param(ctx, &t, &["Copyable"]), o]);
    let arguments = vec![
        PayloadTyArg::Ty(own),
        origin_argument(ctx, origin(ctx, &binder("View", 1, "o"))),
    ];
    let view = shape(ctx, applied(ctx, "View", arguments));
    let view = generator::generator_constant(ctx, of_view.generator(), view);

    let generic = list(ctx, [type_param(ctx, &t, &["Copyable"])]);
    let generic = generic.over(ctx, function(ctx, &[own], int_type));
    let symbol = PayloadValue::FuncSymbol {
        symbol: "identity".to_string(),
        arguments: Vec::new(),
    };
    let symbol = conversion::constant_as(ctx, held(ctx, symbol), generic);
    let [add, view, symbol] = [add, view, symbol].map(|made| made.expect("a constant"));
    let subject = shape(ctx, ParamType::get(ctx, ParamTypeBody::SelfType).into());
    let member = |ty| type_value::type_member(ctx, subject, ("Tr", "member"), ty);
    vec![
        add,
        view,
        symbol,
        member(add.ty(ctx)),
        param(ctx, "G", 0, "G", add.ty(ctx)),
        param(ctx, "G", 9, "f", generic),
    ]
}

/// Each generator bound whole, in part, and then in the slots a part left
/// open.
#[test]
fn generators_are_bound() {
    let ctx = &registered_context();
    let bind = |generator, args: &[Option<ParamKey>]| {
        let slots: Vec<_> = (args.iter())
            .map(|arg| arg.map_or(PayloadSlot::Unbound, PayloadSlot::Bound))
            .collect();
        generator::bind_params(ctx, generator, &slots, None)
    };
    let int_type = named_types::int(ctx);
    let j = param(ctx, "v", 0, "j", int_type);
    let ints = [int(ctx, 9), int(ctx, 2), j];
    let bool = shape(ctx, named_types::bool(ctx));
    let imm = OriginType::get(ctx, OriginMutSlot::Known(false)).into();
    let origins = [static_at(ctx, false), own_origin(ctx, 7)];
    let origins = origins.map(|origin| value::origin_value(ctx, origin, imm));
    let mut text = String::new();
    for (at, generator) in generators(ctx).into_iter().enumerate() {
        writeln!(text, "# {}", shown(ctx, &Ok(generator))).expect("writes");
        let [whole, parts] = match at {
            0 | 3 | 4 => [
                vec![
                    vec![Some(ints[0]), Some(ints[1])],
                    vec![Some(ints[2]), Some(ints[1])],
                ],
                vec![vec![Some(ints[0]), None], vec![None, Some(ints[2])]],
            ],
            1 => [
                vec![
                    vec![Some(bool), Some(origins[0])],
                    vec![Some(bool), Some(origins[1])],
                ],
                vec![vec![Some(bool), None], vec![None, Some(origins[0])]],
            ],
            _ => [vec![vec![Some(bool)]], vec![vec![None]]],
        };
        let spelled = |args: &[Option<ParamKey>]| {
            let args = args
                .iter()
                .map(|arg| arg.map_or_else(|| "?".to_string(), |arg| source(ctx, arg).to_string()));
            args.collect::<Vec<_>>().join(", ")
        };
        for args in whole.iter().chain([&vec![None; 5], &Vec::new()]) {
            let made = shown(ctx, &bind(generator, args));
            writeln!(text, "[{}] = {made}", spelled(args)).expect("writes");
        }
        for args in &parts {
            let part = bind(generator, args);
            writeln!(text, "[{}] = {}", spelled(args), shown(ctx, &part)).expect("writes");
            let Ok(part) = part else {
                continue;
            };
            let first = &whole[0];
            let rest: Vec<_> = (args.iter().zip(first))
                .filter(|(arg, _)| arg.is_none())
                .map(|(_, rest)| *rest)
                .collect();
            let made = shown(ctx, &bind(part, &rest));
            writeln!(text, "  then [{}] = {made}", spelled(&rest)).expect("writes");
        }
    }
    expect_file!["replacement/generators.txt"].assert_eq(&text);
}

/// A generator's arguments are named outside it and its body inside it: a slot
/// of the signature around the generator is one nearer in the type of what
/// binding every parameter yields, and none is captured by a parameter a
/// partial binding leaves open.
#[test]
fn an_outer_signatures_slot_is_kept_through_a_binding() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let slot = |depth, index| {
        let id = ParamId::signature_slot(depth, index);
        assert_eq!(id.owner.as_ref(), signature_owner(depth).as_ref());
        param(ctx, &id.owner, index, "k", int_type)
    };
    let applied =
        |values: [ParamKey; 3]| samples::applied(ctx, "S", values.map(PayloadTyArg::Val).to_vec());
    let over = |count, body| {
        let declared = (0..count).map(|at| value_param(ctx, CONTRACT_BINDER_OWNER, at, "k"));
        let list = list(ctx, declared);
        let body = generator::body_of(ctx, body).expect("a body");
        list.over(ctx, body)
    };
    let function = |values| function(ctx, &[applied(values)], int_type);
    let three = int(ctx, 3);
    let outer = slot(0, 0);
    // What the generator's body names: its two parameters, and slot 0 of the
    // signature around it.
    let body = [slot(0, 0), slot(0, 1), slot(1, 0)];
    let whole = [outer, three, outer];
    let rest = [slot(1, 0), slot(0, 0), slot(1, 0)];
    for (yielded, whole, rest) in [
        (applied(body), applied(whole), applied(rest)),
        (function(body), function(whole), function(rest)),
    ] {
        let generator = param(ctx, "f", 0, "G", over(2, yielded));
        for (last, expected) in [
            (PayloadSlot::Bound(three), whole),
            (PayloadSlot::Unbound, over(1, rest)),
        ] {
            let args = [PayloadSlot::Bound(outer), last];
            let built = generator::bind_params(ctx, generator, &args, None).expect("binds");
            let ty = built.ty(ctx);
            assert_eq!(
                source(ctx, ty).to_string(),
                source(ctx, expected).to_string()
            );
            assert!(order::same_type(ctx, ty, expected));
        }
    }
}

/// A function type bound to the parameter a generator yields a value of is what
/// the generator yields, and leaves it no generic function.
#[test]
fn a_function_type_bound_in_a_generators_body_is_yielded() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let declared = || list(ctx, [value_param(ctx, CONTRACT_BINDER_OWNER, 0, "n")]);
    let yields = |body| {
        let body = generator::body_of(ctx, body).expect("a body");
        declared().over(ctx, body)
    };
    let contract = function(ctx, &[int_type], int_type);
    let open = yields(type_read(ctx, &binder("f", 0, "T"), &[]));
    let expected = yields(contract);
    assert_ne!(expected, declared().over(ctx, contract));
    let bound = bound(&[(("f", 0), shape(ctx, contract))]);
    assert_eq!(bound.rebound_type(ctx, open), Ok(expected));
}

/// Only the arm a conditional takes is replaced, and so of a chain of
/// propositions the operands up to the one that decides it: the other may read
/// past the end of its list.
#[test]
fn only_a_taken_arm_is_replaced() {
    let ctx = &registered_context();
    let n = param(ctx, "g", 66, "n", named_types::int(ctx));
    let b = param(ctx, "g", 67, "b", named_types::bool(ctx));
    let flags = [true, false].map(|value| ParamKey::boolean(ctx, value));
    let flags = ParamListAttr::constant(ctx, &flags, named_types::bool(ctx));
    let element = ParamListGetAttr::get(ctx, flags, n, None, None).expect("an element");
    let within = infix(ctx, InfixOp::Lt, n, int(ctx, 2));
    let past = infix(ctx, InfixOp::Ge, n, int(ctx, 2));
    let cond = |operands: [ParamKey; 3]| {
        operator::get(ctx, ParamOp::Cond, &operands).expect("a conditional")
    };
    let chain = |and, left| boolean::short_circuit(ctx, and, left, element).expect("a chain");
    let truth = |value| ParamKey::boolean(ctx, value);
    let open = cond([b, element, within]);
    for value in [0, 1, 5] {
        let bound = bound(&[(("g", 66), int(ctx, value))]);
        let first = value == 0;
        let inside = value < 2;
        for (expr, expected) in [
            (
                cond([within, element, b]),
                if inside { truth(first) } else { b },
            ),
            (
                cond([past, b, element]),
                if inside { truth(first) } else { b },
            ),
            (chain(true, within), truth(first)),
            (chain(false, past), truth(first || !inside)),
        ] {
            let what = format!("{} at {value}", source(ctx, expr));
            assert_eq!(bound.rebound_param(ctx, expr), Ok(expected), "{what}");
        }
        assert_eq!(bound.rebound_param(ctx, open).is_ok(), inside, "{value}");
    }
}

/// An origin's binder is bound in a type, in an origin attribute and its type,
/// and in a struct value's fields and spelling.
#[test]
fn bound_origins_are_replaced() {
    let ctx = &registered_context();
    let view = |origin| applied(ctx, "View", vec![origin_argument(ctx, origin)]);
    let made = |origin| {
        let ty = view(origin);
        let origin = value::origin_value(ctx, origin, ty);
        let fields = [PayloadField {
            name: "_mlir_origin".to_string(),
            value: origin,
        }];
        let spelling = struct_value::apply(ctx, "View.__init__", Vec::new(), ty);
        [
            shape(ctx, ty),
            origin,
            struct_value::struct_value(ctx, &fields, spelling),
            UnknownAttr::get(ctx, ty),
        ]
    };
    for value in [
        static_at(ctx, false),
        own_origin(ctx, 4),
        untracked(ctx, true),
        self_origin(ctx, OriginMutSlot::Known(false)),
    ] {
        let mut bound = ParameterEvaluator::new();
        bound.set_origin_binding(&origin_binder(1).id, value);
        for (open, expected) in made(own_origin(ctx, 1)).into_iter().zip(made(value)) {
            assert_eq!(bound.rebound_param(ctx, open), Ok(expected));
        }
    }
}

/// A generator type inside another declares its parameters at the same slots,
/// and hides a binding of the outer one's.
#[test]
fn a_nested_generators_own_parameters_are_hidden() {
    let ctx = &registered_context();
    let own = param(ctx, CONTRACT_BINDER_OWNER, 0, "n", named_types::int(ctx));
    let of = |argument| applied(ctx, "S", vec![PayloadTyArg::Val(argument)]);
    let inner = list(ctx, [value_param(ctx, CONTRACT_BINDER_OWNER, 0, "n")]).over(ctx, of(own));
    let held = |argument| {
        let arguments = vec![PayloadTyArg::Val(argument), PayloadTyArg::Ty(inner)];
        applied(ctx, "P", arguments)
    };
    let bound = bound(&[((CONTRACT_BINDER_OWNER, 0), int(ctx, 3))]);
    assert_eq!(bound.rebound_type(ctx, held(own)), Ok(held(int(ctx, 3))));
}

/// A constraint and a default inside a function type name a parameter of a
/// signature around it, and take what is bound to it.
#[test]
fn an_outer_parameter_a_declaration_names_is_replaced() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let contract = function(ctx, &[int_type], int_type);
    let twice = || PayloadValue::FuncSymbol {
        symbol: "twice".to_string(),
        arguments: Vec::new(),
    };
    let bound = bound(&[
        (("f", 0), shape(ctx, int_type)),
        (("f", 1), int(ctx, 3)),
        (("f", 2), ParamKey::boolean(ctx, true)),
        (
            ("f", 3),
            conversion::constant_as(ctx, held(ctx, twice()), contract).expect("a symbol"),
        ),
    ]);
    let named =
        |name, slot| PayloadOperand::Param(PayloadBinder::from_ref(&binder("f", slot, name)));
    let conforms = |operand| ConstraintPayload::Conforms {
        operand,
        trait_name: "Copyable".to_string(),
    };
    let positive = |operand| ConstraintPayload::Gt(operand, PayloadOperand::Value(int(ctx, 0)));
    let n = param(ctx, "f", 1, "n", int_type);
    let three = int(ctx, 3);
    let reading = |slot| {
        let o = origin_param(ctx, &binder("g", 0, "o"), slot);
        list(ctx, [o]).over(ctx, contract)
    };
    let forwarding = |default| {
        let mut f = Parameter::of_value(&binder("g", 0, "f"), contract);
        f.pog.default = PogDefault::Callable(CallableDefaultKey::new(ctx, default));
        list(ctx, [f]).over(ctx, contract)
    };
    let m = PayloadBinder::from_ref(&binder("f", 2, "m"));
    let h = PayloadBinder::from_ref(&binder("f", 3, "h"));
    for (open, closed) in [
        (
            declaring(ctx, None, Some(conforms(named("T", 0))), int_type),
            declaring(
                ctx,
                None,
                Some(conforms(PayloadOperand::Type(int_type))),
                int_type,
            ),
        ),
        (
            declaring(ctx, Some(n), Some(positive(named("n", 1))), int_type),
            declaring(
                ctx,
                Some(three),
                Some(positive(PayloadOperand::Value(three))),
                int_type,
            ),
        ),
        (
            reading(OriginMutSlot::of_binder(ctx, &m)),
            reading(OriginMutSlot::Known(true)),
        ),
        (
            forwarding(CallableDefaultPayload::Parameter(h)),
            forwarding(CallableDefaultPayload::Symbol {
                symbol: "twice".to_string(),
                arguments: Vec::new(),
            }),
        ),
    ] {
        assert!(utils::is_parametric(ctx, open), "{}", source(ctx, open));
        assert!(
            !utils::is_parametric(ctx, closed),
            "{}",
            source(ctx, closed)
        );
        assert_eq!(bound.rebound_type(ctx, open), Ok(closed));
    }
}

/// A constant that names nothing bound is itself, and one that does keeps its
/// type, each bound parameter below it replaced, the ones of its type among them.
#[test]
fn a_constant_keeps_its_type_where_its_value_changes() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let bound = bound(&[(("f", 0), shape(ctx, int_type))]);
    let held = |ty| StructAttr::get(ctx, nested(ctx, [PayloadValue::Type(ty)]));
    let boxed = |ty, value| {
        let ty = applied(ctx, "Box", vec![PayloadTyArg::Ty(ty)]);
        let name = "value".to_string();
        LITStructAttr::constant(ctx, ty, vec![PayloadField { name, value }])
    };
    let alternative = |ty, value| VariantAttr::get(ctx, value, 1, vec![int_type, ty]);
    let array = |ty, value| ArrayAttr::get(ctx, vec![value], ty);
    let open = type_read(ctx, &binder("f", 0, "T"), &[]);
    let zero = int(ctx, 0);
    for (open, closed) in [
        (held(open), held(int_type)),
        (boxed(open, zero), boxed(int_type, zero)),
        (boxed(int_type, held(open)), boxed(int_type, held(int_type))),
        (alternative(open, zero), alternative(int_type, zero)),
        (array(open, zero), array(int_type, zero)),
    ] {
        assert_ne!(open, closed);
        assert_eq!(bound.rebound_constant(ctx, open), Ok(closed));
        assert_eq!(bound.rebound_constant(ctx, closed), Ok(closed));
    }
    let copyable = traits(ctx, &["Copyable"]);
    let listed = |ty| ParamListAttr::of_types(ctx, &[ty], copyable);
    let open = listed(type_read(ctx, &binder("f", 0, "T"), &[]));
    assert_eq!(bound.rebound_constant(ctx, open), Ok(listed(int_type)));
}

/// A pack bound to another pack, as `f[*Us]()` binds it, is that pack's
/// spread, bounded by traits or by a trait-valued parameter.
#[test]
fn a_forwarded_pack_is_the_spread_of_the_pack_it_is_bound_to() {
    use crate::kgen::parameter_evaluator::type_pack_type;
    let ctx = &registered_context();
    let bounds = vec!["Writable".to_string()];
    for trait_param in [None, Some(PayloadBinder::from_ref(&binder("g", 1, "Tr")))] {
        let spread = |owner, name: &str| -> TypeHandle {
            let body = ParamTypeBody::Binder {
                binder: PayloadBinder::from_ref(&binder(owner, 0, name)),
                bounds: bounds.clone(),
                callable_bound: None,
                trait_param: trait_param.clone(),
            };
            ParamType::get(ctx, body).into()
        };
        let list = type_pack_type(ctx, &bounds, trait_param.as_ref());
        let bound = bound(&[(("f", 0), param(ctx, "g", 0, "Us", list))]);
        let (open, forwarded) = (spread("f", "*Ts"), spread("g", "*Us"));
        let pack = |element| -> TypeHandle { VariadicPackType::get(ctx, element).into() };
        assert_eq!(bound.rebound_type(ctx, open), Ok(forwarded));
        assert_eq!(bound.rebound_type(ctx, pack(open)), Ok(pack(forwarded)));
    }
    let bound = bound(&[(("f", 0), int_and_bool(ctx))]);
    let open = type_read(ctx, &binder("f", 0, "*Ts"), &["Writable"]);
    let types = vec![named_types::int(ctx), named_types::bool(ctx)];
    let spread = RuntimePackType::get(ctx, types).into();
    assert_eq!(bound.rebound_type(ctx, open), Ok(spread));
}

/// A vector's width is known once its lane count is closed, a quotient among
/// them, and an expression within an origin is replaced wherever a type holds
/// the origin.
#[test]
fn a_types_slots_and_origins_are_replaced() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let n = param(ctx, "g", 70, "n", int_type);
    let half = infix(ctx, InfixOp::FloorDiv, n, int(ctx, 2));
    let length = length_of(ctx, half);
    let int32 = SimdDtypeSlot::Known(PayloadDtype(Dtype::Int32));
    let open = vector(ctx, &int32, &SimdWidthSlot::Expr(length)).expect("a vector");
    let bound = bound(&[(("g", 70), int(ctx, 4))]);
    let replaced = bound.rebound_type(ctx, open).expect("replaces");
    assert!(order::same_type(ctx, replaced, simd(ctx, Dtype::Int32, 2)));

    let element = |index| {
        let element = step(ctx, own_origin(ctx, 3), PayloadSeg::Element(index));
        mut_cast(ctx, element, OriginMutSlot::Known(true))
    };
    let space = || PayloadAddressSpace::Known(0);
    let reference = |index| RefType::get(ctx, int_type, element(index), space()).into();
    let pack = |index| RefPackType::get(ctx, vec![int_type], element(index)).into();
    let (open, known) = (PayloadIndex::Expr(n), PayloadIndex::Known(4));
    assert_eq!(
        bound.rebound_type(ctx, reference(open.clone())),
        Ok(reference(known.clone()))
    );
    assert_eq!(bound.rebound_type(ctx, pack(open)), Ok(pack(known)));
}

/// The parameters a type names are its own, and not the ones a signature
/// within it declares.
#[test]
fn a_types_references_leave_out_a_nested_signatures() {
    let ctx = &registered_context();
    let int_type = named_types::int(ctx);
    let own = param(ctx, "f", 0, "n", int_type);
    let hidden = param(ctx, CONTRACT_BINDER_OWNER, 0, "n", int_type);
    let nested = list(ctx, [value_param(ctx, CONTRACT_BINDER_OWNER, 0, "n")])
        .over(ctx, applied(ctx, "S", vec![PayloadTyArg::Val(hidden)]));
    let arguments = vec![PayloadTyArg::Val(own), PayloadTyArg::Ty(nested)];
    let part = PayloadTyArg::Ty(applied(ctx, "P", arguments));
    let named: Vec<_> = parameter_references(ctx, &part)
        .expect("walks")
        .into_iter()
        .map(|binder| (binder.owner, binder.slot))
        .collect();
    assert_eq!(named, [("f".to_string(), 0)]);
}

/// A function type names an origin parameter outside it one signature further
/// out: binding that one leaves the function type's own of the same slot, and
/// a slot of the signature around it is raised with it.
#[test]
fn an_origin_outside_a_function_type_is_replaced_within_it() {
    let ctx = &registered_context();
    let contract = |depth| {
        let id = ParamId::signature_slot(depth, 0);
        origin(ctx, &binder(&id.owner, id.slot, "o"))
    };
    let over = |outer| {
        let views = [contract(0), outer]
            .map(|named| samples::applied(ctx, "View", vec![origin_argument(ctx, named)]));
        let own = origin_param(
            ctx,
            &binder(CONTRACT_BINDER_OWNER, 0, "o"),
            OriginMutSlot::Known(true),
        );
        list(ctx, [own]).over(ctx, function(ctx, &views, named_types::int(ctx)))
    };
    let place = static_at(ctx, false);
    for (id, named) in [
        (ParamId::new("f", 0), own_origin(ctx, 0)),
        (ParamId::signature_slot(0, 0), contract(1)),
    ] {
        let open = over(named);
        let references = parameter_references(ctx, &PayloadTyArg::Ty(open)).expect("walks");
        let references: Vec<_> = references.iter().map(PayloadBinder::param_id).collect();
        assert_eq!(references, std::slice::from_ref(&id));
        for (value, expected) in [(place, place), (contract(0), contract(1))] {
            let mut bound = ParameterEvaluator::new();
            bound.set_origin_binding(&id, value);
            assert_eq!(bound.rebound_type(ctx, open), Ok(over(expected)));
        }
    }
}

/// A reference at a known mutability casts the origin its binder is replaced
/// by, since the canonical spelling holds no cast of a binder.
#[test]
fn a_known_mutability_is_kept_over_a_replaced_origin() {
    let ctx = &registered_context();
    let mutable = OriginMutSlot::Known(true);
    let constants = static_at(ctx, false);
    let mut bound = ParameterEvaluator::new();
    bound.set_origin_binding(&origin_binder(3).id, constants);
    let cast = mut_cast(ctx, constants, mutable.clone());
    assert_ne!(cast, constants);
    assert_eq!(
        bound.rebound_type(ctx, reference(ctx, own_origin(ctx, 3), mutable.clone())),
        Ok(reference(ctx, cast, mutable))
    );
}

/// A reference as mutable as a parameter is as mutable as the caller's once a call
/// binds the storage of the caller's `Bool` to it.
#[test]
fn a_references_mutability_is_a_binders_one_read() {
    let ctx = &registered_context();
    let over = |mutability| {
        let binder = PayloadBinder::from_ref(&mutability);
        reference(
            ctx,
            own_origin(ctx, 1),
            OriginMutSlot::of_binder(ctx, &binder),
        )
    };
    let open = over(binder("Box.get", 0, "$self_is_mut"));
    for (slot, name) in ["$b_is_mut", "m"].into_iter().enumerate() {
        let caller = binder("total", slot, name);
        let read = boolean::mutability_read(ctx, &PayloadBinder::from_ref(&caller));
        let storage = boolean::image(ctx, BoolDomain::Bool, read, None).expect("a storage");
        let bound = bound(&[(("Box.get", 0), storage)]);
        assert_eq!(bound.rebound_type(ctx, open), Ok(over(caller)), "{name}");
    }
}

/// A reference to a union is as mutable as both its members, and a member's
/// binder replaced leaves the other's.
#[test]
fn a_union_references_mutability_is_replaced_by_member() {
    let ctx = &registered_context();
    let over = |slot| {
        let members = [1, 3].map(|id| own_origin(ctx, id));
        reference(ctx, union(ctx, members), slot)
    };
    let [first, second] = [0, 2].map(|slot| {
        let binder = binder("either", slot, &format!("m{slot}"));
        OriginMutSlot::of_binder(ctx, &PayloadBinder::from_ref(&binder))
    });
    let both = first.and(ctx, &second).expect("two `Bool`s");
    assert!(!both.reads_binder(ctx));
    let open = over(both);
    let truth = |value| ParamKey::boolean(ctx, value);
    for (values, expected) in [
        (vec![(("either", 0), truth(true))], second),
        (
            vec![(("either", 2), truth(false))],
            OriginMutSlot::Known(false),
        ),
        (
            vec![(("either", 0), truth(true)), (("either", 2), truth(true))],
            OriginMutSlot::Known(true),
        ),
    ] {
        assert_eq!(bound(&values).rebound_type(ctx, open), Ok(over(expected)));
    }
}

/// A reference to a field of an argument, or to a union of arguments, is over
/// the origins the arguments' binders are replaced by.
#[test]
fn a_references_projected_origin_is_replaced() {
    let ctx = &registered_context();
    let field = |id| step(ctx, own_origin(ctx, id), PayloadSeg::Field("x".to_string()));
    let both = |ids: [usize; 2]| union(ctx, ids.map(|id| own_origin(ctx, id)));
    let over = |origin| reference(ctx, origin, OriginMutSlot::Known(true));
    let mut bound = ParameterEvaluator::new();
    for (slot, by) in [(1, 7), (3, 8)] {
        bound.set_origin_binding(&origin_binder(slot).id, own_origin(ctx, by));
    }
    assert_eq!(bound.rebound_type(ctx, over(field(1))), Ok(over(field(7))));
    assert_eq!(
        bound.rebound_type(ctx, over(both([1, 3]))),
        Ok(over(both([7, 8])))
    );
}

/// An origin's step reads the value a parameter is bound to
/// (`o._get_element[index]`), beside the origin its own binder is.
#[test]
fn an_origins_step_is_rebound() {
    let ctx = &registered_context();
    let index = param(ctx, "S", 0, "index", named_types::int(ctx));
    let element = |id, index| step(ctx, own_origin(ctx, id), PayloadSeg::Element(index));
    let read = element(1, PayloadIndex::Expr(index));
    let mut bound = bound(&[(("S", 0), int(ctx, 2))]);
    assert_eq!(
        bound.rebound_param(ctx, read),
        Ok(element(1, PayloadIndex::Known(2)))
    );
    bound.set_origin_binding(&origin_binder(1).id, own_origin(ctx, 7));
    assert_eq!(
        bound.rebound_param(ctx, read),
        Ok(element(7, PayloadIndex::Known(2)))
    );
}
