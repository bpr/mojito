//! A struct's associated type at the arguments of an instance.

use super::*;
use crate::kgen::param::binder::ParamRef;
use crate::kgen::param::value::PayloadValue;
use crate::lit::origin::{OriginKey, OriginPayload, static_at};
use crate::lit::types::OriginMutSlot;
use crate::registered_context;
use crate::samples::{
    applied, held, origin, origin_argument, origin_param, structure, type_param, type_read,
};

/// Assert that the member `name` of `declared` at `arguments`, applied to
/// `args`, names `expected`.
fn assert_associated_type(
    ctx: &mut Context,
    (declared, arguments): (&DeclaredStruct, &[PayloadTyArg]),
    (name, args): (&str, &[PayloadTyArg]),
    expected: Option<TypeHandle>,
) {
    let op = import_struct(ctx, &mut Legaliser::default(), declared).expect("imports");
    let named = op.associated_type(ctx, arguments, name, args, None);
    assert_eq!(named, expected);
}

/// The static constants' origin.
fn storage(ctx: &Context) -> OriginKey {
    static_at(ctx, false).origin
}

fn unbound(ctx: &Context) -> OriginKey {
    OriginKey::new(ctx, OriginPayload::Unbound)
}

fn over(ctx: &Context, name: &str, origin: OriginKey) -> TypeHandle {
    applied(ctx, name, vec![origin_argument(ctx, origin)])
}

/// `Bag[o: Origin[mut=False]]`, whose origin is `o1`.
fn bag(ctx: &Context) -> DeclaredStruct {
    let immutable = OriginMutSlot::Known(false);
    let own = origin_param(ctx, &binder("Bag", 1, "o1"), immutable);
    structure(ctx, "Bag", [own], &[])
}

/// [`bag`] whose `IteratorType[iterable_mut: Bool, //, iterable_origin:
/// Origin[mut=iterable_mut]]` is `template`, the member's origin `o2`.
fn iterable(ctx: &Context, template: TypeHandle) -> DeclaredStruct {
    let mut bag = bag(ctx);
    let mutability = PayloadBinder::from_ref(&member_mut());
    bag.types.parameterized = vec![PayloadAssociatedType {
        name: "IteratorType".to_string(),
        params: vec![
            PayloadAssociatedParameter::Value(mutability),
            PayloadAssociatedParameter::Origin(PayloadBinder::from_ref(&member_origin())),
        ],
        template,
    }];
    bag
}

/// The `iterable_mut` binder of [`iterable`]'s member.
fn member_mut() -> ParamRef {
    binder("Bag.IteratorType", 0, "iterable_mut")
}

/// The `iterable_origin` binder of [`iterable`]'s member.
fn member_origin() -> ParamRef {
    binder("Bag.IteratorType", 1, "o2")
}

/// The origin of [`bag`].
fn own(ctx: &Context) -> OriginKey {
    origin(ctx, &binder("Bag", 1, "o1"))
}

fn mutable(ctx: &Context, mutable: bool) -> PayloadTyArg {
    PayloadTyArg::Val(held(ctx, PayloadValue::Bool(mutable)))
}

/// The whole application `IteratorType[mutable, origin]` of [`iterable`]'s
/// member.
fn member(ctx: &Context, mutability: bool, origin: OriginKey) -> [PayloadTyArg; 2] {
    [mutable(ctx, mutability), origin_argument(ctx, origin)]
}

#[test]
fn an_associated_type_binds_the_struct_s_own_origin() {
    let ctx = &mut registered_context();
    let bag = iterable(ctx, over(ctx, "BagIter", own(ctx)));
    let instance = [origin_argument(ctx, storage(ctx))];
    let member = member(ctx, false, unbound(ctx));
    let expected = over(ctx, "BagIter", storage(ctx));
    let read = ("IteratorType", &member[..]);
    assert_associated_type(ctx, (&bag, &instance), read, Some(expected));
}

#[test]
fn a_self_iterator_binds_its_own_origin() {
    let ctx = &mut registered_context();
    let own = over(ctx, "Bag", own(ctx));
    let instance = [origin_argument(ctx, storage(ctx))];
    let expected = over(ctx, "Bag", storage(ctx));
    let walk = iterable(ctx, own);
    let member = member(ctx, false, storage(ctx));
    let read = ("IteratorType", &member[..]);
    assert_associated_type(ctx, (&walk, &instance), read, Some(expected));
    let mut unparameterized = bag(ctx);
    unparameterized.types.associated = vec![("Walk".to_string(), own)];
    let read = ("Walk", &[][..]);
    assert_associated_type(ctx, (&unparameterized, &instance), read, Some(expected));
}

/// `Box[T]` whose `Wrap[U]` is `Pair[Self.T, U]`, and whose `Wrap[n: Int]` is
/// `Pair[Self.T, n]`.
#[test]
fn a_member_s_parameter_is_bound() {
    let ctx = &mut registered_context();
    let [int, bool] = [named_types::int(ctx), named_types::bool(ctx)];
    let t = binder("Box", 0, "T");
    let u = binder("Box.Wrap", 0, "U");
    let own = PayloadBinder::from_ref(&u);
    let three = PayloadTyArg::Val(held(ctx, PayloadValue::Int(3)));
    for (parameter, spelled, argument) in [
        (
            PayloadAssociatedParameter::Type(own.clone()),
            PayloadTyArg::Ty(type_read(ctx, &u, &[])),
            PayloadTyArg::Ty(int),
        ),
        (
            PayloadAssociatedParameter::Value(own),
            PayloadTyArg::Val(read(ctx, &binder("Box.Wrap", 0, "n"), int)),
            three,
        ),
    ] {
        let pair = |first, second| applied(ctx, "Pair", vec![PayloadTyArg::Ty(first), second]);
        let template = pair(type_read(ctx, &t, &[]), spelled);
        let expected = pair(bool, argument.clone());
        let mut boxed = structure(ctx, "Box", [type_param(ctx, &t, &[])], &[]);
        boxed.types.parameterized = vec![PayloadAssociatedType {
            name: "Wrap".to_string(),
            params: vec![parameter],
            template,
        }];
        let instance = [PayloadTyArg::Ty(bool)];
        let read = ("Wrap", &[argument][..]);
        assert_associated_type(ctx, (&boxed, &instance), read, Some(expected));
    }
}

/// `BagIter[iterable_mut, origin]`, its `mut=` slot reading the member's own
/// binder.
#[test]
fn a_member_s_own_mutability_is_bound() {
    let ctx = &mut registered_context();
    let bool = named_types::bool(ctx);
    let deferred = PayloadTyArg::Val(read(ctx, &member_mut(), bool));
    let bag_iter = |ctx: &Context, mutability, origin| {
        applied(
            ctx,
            "BagIter",
            vec![mutability, origin_argument(ctx, origin)],
        )
    };
    let bag = iterable(
        ctx,
        bag_iter(ctx, deferred.clone(), origin(ctx, &member_origin())),
    );
    let (storage, unbound) = (storage(ctx), unbound(ctx));
    let instance = [origin_argument(ctx, storage)];
    for (mutability, origin) in [
        (mutable(ctx, true), storage),
        (mutable(ctx, false), storage),
        (deferred, unbound),
    ] {
        let member = [mutability.clone(), origin_argument(ctx, origin)];
        let expected = bag_iter(ctx, mutability, origin);
        let read = ("IteratorType", &member[..]);
        assert_associated_type(ctx, (&bag, &instance), read, Some(expected));
    }
    let read = ("IteratorType", &instance[..]);
    assert_associated_type(ctx, (&bag, &instance), read, None);
}

#[test]
fn an_instance_over_its_own_origin_keeps_the_binder() {
    let ctx = &mut registered_context();
    let iterator = over(ctx, "BagIter", own(ctx));
    let bag = iterable(ctx, iterator);
    let instance = [origin_argument(ctx, own(ctx))];
    let member = member(ctx, false, storage(ctx));
    let read = ("IteratorType", &member[..]);
    assert_associated_type(ctx, (&bag, &instance), read, Some(iterator));
    assert_associated_type(ctx, (&bag, &[]), read, None);
}
