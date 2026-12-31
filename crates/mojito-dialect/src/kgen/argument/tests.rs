//! What an argument answers. The answers over each argument are recorded in
//! `tests/arguments.txt`.

use std::fmt::Write as _;

use expect_test::expect_file;
use mojito_ast::ast::Dtype;
use pliron::context::Context;

use super::*;
use crate::display::source;
use crate::kgen::param::ParamKey;
use crate::kgen::param::attrs::UnknownAttr;
use crate::kgen::param::list::{type_list, value_list};
use crate::kgen::param::type_value::{type_expr, type_shape};
use crate::kgen::param::value::{
    PayloadCell, PayloadLane, PayloadMemory, PayloadValueField, constant, constant_of,
};
use crate::kgen::types::{StringType, TypeType};
use crate::lit::types::MetaType;
use crate::samples::{
    self, binder, function, list, list_type, nested, origin_argument, own_origin, traits,
    type_param, type_read,
};
use crate::types::PayloadDtype;
use crate::{named_types, registered_context};

fn read(ctx: &Context, name: &str, ty: TypeHandle) -> ParamKey {
    samples::read(ctx, &binder("S", 0, name), ty)
}

/// The type parameter `T`.
fn parameter(ctx: &Context) -> TypeHandle {
    type_read(ctx, &binder("S", 1, "T"), &[])
}

/// `f[T]`, a placeholder while `T` is open.
fn applied_symbol(ctx: &Context) -> ParamKey {
    let symbol = PayloadValue::FuncSymbol {
        symbol: "f".to_string(),
        arguments: vec![PayloadTyArg::Ty(parameter(ctx))],
    };
    nested(ctx, [symbol])[0]
}

/// Each argument the readers are asked of, closed and open.
fn arguments(ctx: &Context) -> Vec<PayloadTyArg> {
    let text = || PayloadValue::Str("s".to_string());
    let (int, bool) = (named_types::int(ctx), named_types::bool(ctx));
    let closed = [
        PayloadValue::Int(4),
        PayloadValue::Bool(true),
        PayloadValue::Simd {
            dtype: PayloadDtype(Dtype::Bool),
            lanes: vec![PayloadLane::Bool(true)],
        },
        text(),
        PayloadValue::KgenString("s".to_string()),
        PayloadValue::Trait(vec!["Writable".to_string()]),
        PayloadValue::Type(int),
        PayloadValue::RemovedArg,
        PayloadValue::Tuple(nested(
            ctx,
            [PayloadValue::Int(1), PayloadValue::Bool(false)],
        )),
        PayloadValue::Tuple(nested(
            ctx,
            [PayloadValue::Type(int), PayloadValue::Type(bool)],
        )),
        PayloadValue::Tuple(nested(ctx, [text(), PayloadValue::Int(1)])),
        PayloadValue::List(nested(ctx, [text()])),
        PayloadValue::Struct {
            name: "P".to_string(),
            fields: vec![PayloadValueField {
                name: "x".to_string(),
                value: samples::held(ctx, text()),
            }],
        },
        PayloadValue::Pointer {
            memory: PayloadMemory::Slots(vec![
                PayloadCell::Empty,
                PayloadCell::Written(samples::held(ctx, text())),
            ]),
            offset: 0,
        },
        PayloadValue::FuncSymbol {
            symbol: "f".to_string(),
            arguments: Vec::new(),
        },
    ];
    let any: TypeHandle = TypeType::get(ctx).into();
    let thin = function(ctx, &[], int);
    let generic = list(ctx, [type_param(ctx, &binder("g", 0, "U"), &[])]);
    let n = read(ctx, "n", int);
    let open = [
        n,
        read(ctx, "b", bool),
        read(ctx, "s", StringType::get(ctx).into()),
        read(
            ctx,
            "t",
            MetaType::get(ctx, traits(ctx, &["AnyType"])).into(),
        ),
        read(ctx, "f", thin),
        read(ctx, "g", generic.over(ctx, thin)),
        read(ctx, "Ts", list_type(ctx, any)),
        read(ctx, "vs", list_type(ctx, int)),
        type_shape(ctx, parameter(ctx), any),
        type_list(ctx, &[int, parameter(ctx)]),
        value_list(ctx, vec![n, constant(ctx, int, PayloadValue::Int(1))]).expect("a list"),
        UnknownAttr::get(ctx, bool),
    ];
    let closed = closed.map(|value| {
        let placed = constant_of(ctx, value.clone());
        placed.unwrap_or_else(|_| constant(ctx, any, value))
    });
    let symbol = constant(
        ctx,
        any,
        applied_symbol(ctx).value(ctx).expect("a constant").clone(),
    );
    (closed
        .into_iter()
        .chain([symbol])
        .chain(open)
        .map(PayloadTyArg::Val))
    .chain([
        PayloadTyArg::Ty(int),
        PayloadTyArg::Ty(parameter(ctx)),
        origin_argument(ctx, own_origin(ctx, 3)),
    ])
    .collect()
}

/// What an argument answers: the readers that hold of it, and its elements.
///
/// A one-lane mask is no `Bool`, and a generic function's type is a generator
/// but no compile-time datum.
#[test]
fn an_argument_answers_what_it_is() {
    type Reader = fn(&PayloadTyArg, &Context) -> bool;
    let ctx = &registered_context();
    let readers: [(&str, Reader); 9] = [
        ("list", PayloadTyArg::is_parameter_list),
        ("trait", PayloadTyArg::is_trait_valued),
        ("metatype", PayloadTyArg::is_metatype_valued),
        ("compile time", PayloadTyArg::is_compile_time_only),
        ("attribute", PayloadTyArg::is_parameter_attribute),
        ("symbolic", PayloadTyArg::is_symbolic),
        ("bool", |it, ctx| it.as_bool(ctx).is_some()),
        ("bound", |it, ctx| it.bound_value(ctx).is_some()),
        ("binder", |it, ctx| it.as_binder(ctx).is_some()),
    ];
    let mut text = String::new();
    for argument in arguments(ctx) {
        let held: Vec<_> = (readers.iter())
            .filter(|(_, holds)| holds(&argument, ctx))
            .map(|(name, _)| *name)
            .collect();
        let line = format!("{}: {}", source(ctx, &argument), held.join(", "));
        writeln!(text, "{}", line.trim_end()).expect("writes");
        let types = argument.type_list_elements(ctx).unwrap_or_default();
        for ty in types {
            writeln!(text, "  type {}", source(ctx, ty)).expect("writes");
        }
        let Some(values) = argument.value_list_elements(ctx) else {
            continue;
        };
        for value in &values {
            writeln!(text, "  value {}", source(ctx, value)).expect("writes");
        }
        let list = PayloadTyArg::value_list(ctx, &values);
        let again = list.ok().and_then(|list| list.value_list_elements(ctx));
        assert_eq!(again, Some(values));
    }
    expect_file!["tests/arguments.txt"].assert_eq(&text);
}

/// A type read out of a list of a trait's types is typed by the trait, and
/// bound as a plain type.
#[test]
fn a_type_is_bound_as_a_plain_type() {
    let ctx = &registered_context();
    let typed = type_shape(ctx, parameter(ctx), traits(ctx, &["Writable"]));
    let bound = PayloadTyArg::value(ctx, typed);
    assert_ne!(bound, PayloadTyArg::Val(typed));
    assert_eq!(bound, PayloadTyArg::Val(type_expr(ctx, parameter(ctx))));
    let read = read(ctx, "n", named_types::int(ctx));
    assert_eq!(PayloadTyArg::value(ctx, read), PayloadTyArg::Val(read));
}

/// A pack's trait is a value of the trait type every trait refines, and an
/// open function symbol is bound to nothing.
#[test]
fn a_built_argument_is_a_value_of_its_type() {
    let ctx = &registered_context();
    let writable = || vec!["Writable".to_string()];
    let pack_trait = PayloadTyArg::pack_trait(ctx, writable());
    assert_eq!(
        pack_trait,
        PayloadTyArg::trait_value(ctx, writable(), vec!["AnyType".to_string()]),
    );
    assert_ne!(
        pack_trait,
        PayloadTyArg::trait_value(ctx, writable(), vec!["Copyable".to_string()]),
    );
    let held = pack_trait.as_constant(ctx).expect("a constant");
    assert_eq!(held.value(ctx), Some(&PayloadValue::Trait(writable())));
    let placed = PayloadTyArg::constant(ctx, applied_symbol(ctx)).expect("a placeholder");
    assert_eq!(placed.as_constant(ctx), Some(applied_symbol(ctx)));
    assert_eq!(placed.bound_value(ctx), None);
}

/// A type held at a trait it conforms to is one argument with the type itself.
#[test]
fn a_value_argument_holds_a_type_at_the_type_of_types() {
    let ctx = &registered_context();
    let bound = traits(ctx, &["Copyable"]);
    for ty in [named_types::int(ctx), parameter(ctx)] {
        let held = type_shape(ctx, ty, bound);
        assert_ne!(PayloadTyArg::Val(held), PayloadTyArg::type_value(ctx, ty));
        assert_eq!(
            PayloadTyArg::Val(argument_key(ctx, held)),
            PayloadTyArg::type_value(ctx, ty),
        );
    }
    let key = read(ctx, "n", named_types::int(ctx));
    assert_eq!(argument_key(ctx, key), key);
}
