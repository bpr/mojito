use std::collections::BTreeSet;
use std::fmt::Write as _;

use expect_test::expect_file;
use pliron::parsable::{Parsable, parse_from_str};
use pliron::printable::Printable;

use super::*;
use crate::kgen::func::FuncSignature;
use crate::kgen::param::PayloadBinder;
use crate::kgen::param::domain::spelled_type;
use crate::kgen::parameter_evaluator::ParameterEvaluator;
use crate::lit::signature::{FnOriginMetadata, PayloadCapture};
use crate::named_types;
use crate::registered_context;
use crate::samples::{
    self, binder, function_of, held, origin, own_origin, read, reference, signature,
};
use crate::types::PayloadAddressSpace;

/// Every [`OriginPayload`] form's name; a new form fails to compile here until
/// a sample covers it.
const fn form_name(origin: &OriginPayload) -> &'static str {
    match origin {
        OriginPayload::Binder(_) => "Binder",
        OriginPayload::SelfRef => "SelfRef",
        OriginPayload::Local(_) => "Local",
        OriginPayload::OriginOf(_) => "OriginOf",
        OriginPayload::StaticRoot => "StaticRoot",
        OriginPayload::Field { .. } => "Field",
        OriginPayload::Element { .. } => "Element",
        OriginPayload::Interior { .. } => "Interior",
        OriginPayload::Subtree(_) => "Subtree",
        OriginPayload::AnyIndex(_) => "AnyIndex",
        OriginPayload::Union(_) => "Union",
        OriginPayload::Set(_) => "Set",
        OriginPayload::Untracked => "Untracked",
        OriginPayload::Any => "Any",
        OriginPayload::MutCast(_) => "MutCast",
        OriginPayload::Unbound => "Unbound",
        OriginPayload::Implicit { .. } => "Implicit",
    }
}

/// How many of them a reference's origin takes: every one but a set, which
/// only an argument is.
const FORMS: usize = 16;

fn place(ctx: &Context, root: u32) -> OriginKey {
    owner_origin(ctx, OwnerId(root), OriginMutSlot::Known(true))
}

fn implicit(ctx: &Context, depth: u32, index: u32) -> OriginKey {
    implicit_origin(ctx, depth, index, OriginMutSlot::Known(false))
}

fn field(name: &str) -> PayloadSeg {
    PayloadSeg::Field(name.to_string())
}

fn interior(tag: &str) -> PayloadSeg {
    PayloadSeg::Interior(PayloadTag::Known(tag.to_string()))
}

const fn element(index: i64) -> PayloadSeg {
    PayloadSeg::Element(PayloadIndex::Known(index))
}

/// The union of `members` as it is stored, reduced or not.
fn stored_union(ctx: &Context, members: Vec<OriginKey>) -> OriginKey {
    let ty = union_type(ctx, &members);
    OriginKey::new(ctx, OriginPayload::Union(members), ty)
}

fn static_storage(ctx: &Context) -> OriginKey {
    static_at(ctx, false)
}

/// The mutability the parameter `name` in slot `slot` of `g` decides.
fn deciding(ctx: &Context, slot: usize, name: &str) -> OriginMutSlot {
    OriginMutSlot::of_binder(ctx, &PayloadBinder::from_ref(&binder("g", slot, name)))
}

/// Every sampled origin a program can hold, projections of one place and of
/// one binder beside it, and unions and casts of those: no `origin_of(o)` is
/// projected, since its projection is `o`'s.
fn related(ctx: &mut Context) -> Vec<OriginKey> {
    let mut origins: Vec<_> = (samples::origins(ctx).into_iter())
        .map(|sample| sample.node)
        .collect();
    let ctx = &*ctx;
    origins.retain(|origin| {
        let (root, path) = root_and_path(ctx, *origin);
        path.is_empty() || !matches!(root.get(ctx), OriginPayload::OriginOf(_))
    });
    let i = read(ctx, &binder("f", 0, "i"), named_types::int(ctx));
    let paths = [
        vec![field("a")],
        vec![PayloadSeg::AnyIndex],
        vec![element(0)],
        vec![element(1)],
        vec![PayloadSeg::Element(PayloadIndex::Expr(i))],
        vec![interior("element")],
        vec![PayloadSeg::Subtree],
        vec![interior("element"), PayloadSeg::Subtree],
        vec![field("a"), element(1)],
    ];
    let o = origin(ctx, &binder("f", 2, "o"));
    for base in [place(ctx, 3), o] {
        origins.extend(paths.iter().map(|path| reprojected(ctx, base, path)));
    }
    let below = |path: &[PayloadSeg]| reprojected(ctx, place(ctx, 3), path);
    let last = implicit(ctx, 0, 2);
    let mutable = || OriginMutSlot::Known(true);
    origins.extend([
        union(ctx, [below(&paths[0]), place(ctx, 4)]),
        union(ctx, [last, o]),
        mut_cast(ctx, last, mutable()),
        mut_cast(ctx, below(&paths[6]), OriginMutSlot::Known(false)),
        reprojected(ctx, last, &paths[7]),
    ]);
    origins
}

fn shown(ctx: &Context, origin: OriginKey) -> String {
    match source(ctx, origin).to_string() {
        empty if empty.is_empty() => "origin_of()".to_string(),
        shown => shown,
    }
}

#[test]
fn samples_cover_every_form() {
    let mut ctx = registered_context();
    let samples = samples::origins(&mut ctx);
    let base = |origin: &OriginKey| match origin.get(&ctx) {
        OriginPayload::Field { base, .. }
        | OriginPayload::Element { base, .. }
        | OriginPayload::Interior { base, .. }
        | OriginPayload::Subtree(base)
        | OriginPayload::AnyIndex(base) => Some(*base),
        _ => None,
    };
    let forms: BTreeSet<_> = (samples.iter())
        .flat_map(|sample| std::iter::successors(Some(sample.node), base))
        .map(|origin| form_name(origin.get(&ctx)))
        .collect();
    assert_eq!(forms.len(), FORMS, "{forms:?}");
}

/// Each sample, as a reference's origin at each permission, prints to a text
/// that parses, in a fresh context, to the type it is there.
#[test]
fn references_round_trip_through_print_and_parse() {
    let references = |ctx: &mut Context| -> Vec<TypeHandle> {
        let origins = samples::origins(ctx);
        let ctx = &*ctx;
        let slots = [
            OriginMutSlot::Known(false),
            OriginMutSlot::Known(true),
            deciding(ctx, 3, "m"),
        ];
        let over = |origin, slot: &OriginMutSlot| {
            let space = PayloadAddressSpace::GENERIC;
            reference(ctx, named_types::int(ctx), origin, slot.clone(), space)
        };
        (origins.iter())
            .flat_map(|sample| slots.iter().map(|slot| over(sample.node, slot)))
            .collect()
    };
    let mut source = registered_context();
    let mut target = registered_context();
    let written = references(&mut source);
    let kept = references(&mut target);
    for (handle, kept) in written.into_iter().zip(kept) {
        let text = handle.disp(&source).to_string();
        let parsed = parse_from_str(TypeHandle::parser(()), &mut target, &text)
            .unwrap_or_else(|error| panic!("`{text}` does not parse: {error}"));
        assert_eq!(parsed.disp(&target).to_string(), text);
        assert_eq!(parsed, kept);
        let spelled = spelled_type(&source, handle);
        assert_eq!(spelled_type(&target, parsed), spelled, "{text}");
    }
}

/// A reference's mutability is its origin's type: one place at two permissions
/// is two origins, a cast of the place where the place's own differs.
#[test]
fn a_reference_holds_its_mutability_as_the_origin_type() {
    let ctx = &registered_context();
    let binder = own_origin(ctx, 0);
    let [imm, mutable] =
        [false, true].map(|known| mut_cast(ctx, binder, OriginMutSlot::Known(known)));
    assert_eq!((imm.uncast(ctx), mutable.uncast(ctx)), (binder, binder));
    let typed = |known| OriginType::get(ctx, OriginMutSlot::Known(known)).into();
    assert_eq!((imm.ty(ctx), mutable.ty(ctx)), (typed(false), typed(true)));
    assert_ne!(imm, mutable);
}

/// Equal sub-origins share one key.
#[test]
fn equal_sub_origins_share_one_key() {
    let ctx = &registered_context();
    let below = step(ctx, place(ctx, 3), field("a"));
    let deeper = stepped(ctx, place(ctx, 3), [field("a"), PayloadSeg::Subtree]);
    assert_eq!(*deeper.get(ctx), OriginPayload::Subtree(below));
}

/// The origins each overlaps, by their place in the list.
#[test]
fn origins_overlap() {
    let mut ctx = registered_context();
    let origins = related(&mut ctx);
    let ctx = &ctx;
    let mut text = String::new();
    for (at, left) in origins.iter().enumerate() {
        let met: Vec<_> = (origins.iter().enumerate())
            .filter(|(_, right)| overlaps(ctx, *left, **right))
            .map(|(at, _)| at.to_string())
            .collect();
        for right in &origins {
            let [one, other] = [(left, right), (right, left)].map(|(l, r)| overlaps(ctx, *l, *r));
            assert_eq!(one, other);
        }
        let line = format!("{at} {}: {}", shown(ctx, *left), met.join(" "));
        writeln!(text, "{}", line.trim_end()).expect("writes");
    }
    expect_file!["tests/overlaps.txt"].assert_eq(&text);
}

/// What each rule over one origin, its root, and its steps answers.
#[test]
fn rules_over_one_origin() {
    let mut ctx = registered_context();
    let origins = related(&mut ctx);
    let ctx = &ctx;
    let path = |path: &[PayloadSeg]| path_display(ctx, "", path);
    let mut text = String::new();
    for origin in origins {
        writeln!(text, "# {}", shown(ctx, origin)).expect("writes");
        if is_untracked(ctx, origin) {
            writeln!(text, "untracked").expect("writes");
        }
        if ends_in_subtree(ctx, origin) {
            let above = shown(ctx, without_subtree(ctx, origin));
            writeln!(text, "the subtree of {above}").expect("writes");
        } else {
            assert_eq!(without_subtree(ctx, origin), origin);
        }
        if let Some(read) = symbolic_cast(ctx, origin) {
            writeln!(text, "cast to {}", source(ctx, read)).expect("writes");
        }
        if let Some((base, _)) = cast_parts(ctx, origin) {
            writeln!(text, "a cast of {}", shown(ctx, base)).expect("writes");
        }
        if let Some((id, steps)) = binder_projection(ctx, origin) {
            writeln!(text, "binder {} at `{}`", id.name, path(&steps)).expect("writes");
        }
        let below = [interior("tag"), PayloadSeg::Subtree];
        let below = shown(ctx, reprojected(ctx, origin, &below));
        writeln!(text, "projected {below}").expect("writes");
    }
    expect_file!["tests/rules.txt"].assert_eq(&text);
}

/// An origin that ends in a projection is the origin below it, and one that
/// does not is none.
#[test]
fn a_projection_is_dropped_where_an_origin_ends_in_it() {
    let ctx = &registered_context();
    let below = |base, path: &[PayloadSeg]| stepped(ctx, base, path.iter().cloned());
    let (place, binder) = (place(ctx, 1), own_origin(ctx, 0));
    let receiver = self_origin(ctx, OriginMutSlot::Known(false));
    let storage = static_storage(ctx);
    let tail = [interior("tag")];
    for (origin, tail, base) in [
        (
            below(place, &[field("a"), interior("tag")]),
            &tail[..],
            Some(below(place, &[field("a")])),
        ),
        (below(binder, &tail), &tail[..], Some(binder)),
        (below(place, &[field("a")]), &tail[..], None),
        (binder, &tail[..], None),
        (below(receiver, &tail), &tail[..], None),
        (storage, &tail[..], None),
        (storage, &[][..], Some(storage)),
    ] {
        let dropped = without_projection(ctx, origin, tail);
        assert_eq!(dropped, base, "`{}`", shown(ctx, origin));
    }
}

/// An origin names no binder where it is a place or untracked storage, or a
/// union of those, below its casts.
#[test]
fn a_place_and_untracked_storage_name_no_binder() {
    let ctx = &registered_context();
    let (x, binder, storage) = (place(ctx, 1), own_origin(ctx, 0), static_storage(ctx));
    let any = |mutable| any_origin(ctx, OriginMutSlot::Known(mutable));
    for (origin, expected) in [
        (x, true),
        (mut_cast(ctx, x, OriginMutSlot::Known(false)), true),
        (storage, true),
        (untracked(ctx, true), true),
        (any(false), true),
        (stored_union(ctx, vec![x, storage]), true),
        (stored_union(ctx, vec![binder, x]), false),
        (stored_union(ctx, Vec::new()), false),
        (binder, false),
        (self_origin(ctx, OriginMutSlot::Known(false)), false),
        (samples::unbound(ctx), false),
    ] {
        let named = names_no_binder(ctx, origin);
        assert_eq!(named, expected, "`{}`", shown(ctx, origin));
    }
}

/// Upstream's named origins are raw attributes: the mutability is the operand
/// a `{}` hole holds, or the spelled one.
#[test]
fn a_named_origin_is_read_back_from_its_attribute() {
    let ctx = &registered_context();
    let shape = |attribute: &str| attribute.split_whitespace().collect::<String>();
    for (origin, mutable) in [
        (any_origin(ctx, OriginMutSlot::Known(true)), true),
        (untracked(ctx, false), false),
        (static_storage(ctx), false),
    ] {
        let spelled = attribute(ctx, origin, mutable).expect("a named origin");
        assert_eq!(
            of_attribute(ctx, &shape(&spelled), None),
            Some((origin, mutable))
        );
    }
    assert_eq!(
        of_attribute(ctx, "#lit.origin.union<>:!lit.origin<{}>", Some(true)),
        Some((untracked(ctx, true), true))
    );
    // The static constants' origin is immutable, and another field of the
    // static origin is no named origin.
    let constants = shape(STATIC_CONSTANTS_ATTRIBUTE);
    assert_eq!(
        of_attribute(ctx, &format!("{constants}:!lit.origin<{{}}>"), Some(true)),
        None
    );
    let other = "#lit.origin.field<#lit.static.origin:!lit.origin<false>,\"x\">:!lit.origin<false>";
    assert_eq!(of_attribute(ctx, other, None), None);
    assert_eq!(attribute(ctx, own_origin(ctx, 0), true), None);
}

/// A call puts its operands' origins in the signature's implicit ones,
/// through a union, a projection, and a cast, each canonical again. One it
/// leaves open, and one of an enclosing signature, stay as they are.
#[test]
fn implicit_origins_take_the_operands() {
    let ctx = &registered_context();
    let implicit = |depth, index| implicit(ctx, depth, index);
    let lent = |index| implicit_origin(ctx, 0, index, OriginMutSlot::Known(true));
    let place = |root| place(ctx, root);
    let (x, y) = (place(1), step(ctx, place(2), field("n")));
    let storage = static_storage(ctx);
    let cast = |base| mut_cast(ctx, base, OriginMutSlot::Known(false));
    for (declared, bound) in [
        (implicit(0, 0), x),
        (implicit(0, 3), implicit(0, 3)),
        (implicit(1, 0), implicit(1, 0)),
        (
            stored_union(ctx, vec![implicit(0, 0), implicit(0, 1)]),
            union(ctx, [x, y]),
        ),
        (stored_union(ctx, vec![implicit(0, 0), x]), x),
        (
            step(ctx, implicit(0, 1), field("m")),
            stepped(ctx, place(2), [field("n"), field("m")]),
        ),
        (cast(lent(0)), cast(x)),
        (cast(lent(2)), storage),
    ] {
        let substituted = substitute_implicit(ctx, declared, &|index| match index {
            0 => Some(x),
            1 => Some(y),
            2 => Some(storage),
            _ => None,
        });
        assert_eq!(substituted, bound, "`{}`", shown(ctx, declared));
    }
}

/// A type behind one more implicit origin names each of its signature's one
/// later, and a function type in it keeps its own.
#[test]
fn a_type_behind_an_implicit_origin_names_each_one_later() {
    let ctx = &registered_context();
    let int = named_types::int(ctx);
    let over = |own, outer| {
        let origin = union(ctx, [implicit(ctx, 0, own), implicit(ctx, 1, outer)]);
        let (slot, space) = (OriginMutSlot::Known(false), PayloadAddressSpace::GENERIC);
        reference(ctx, int, origin, slot, space)
    };
    assert_eq!(behind_implicit(ctx, over(1, 1), 1), Ok(over(2, 1)));
    let mut returning = signature(&[], over(0, 0));
    returning.effects.refresult = true;
    let callable = function_of(
        ctx,
        FuncSignature {
            origins: FnOriginMetadata {
                implicit_origins: 1,
                ..returning.origins
            },
            ..returning
        },
    );
    assert_eq!(behind_implicit(ctx, callable, 1), Ok(callable));
}

/// A rule that refuses a part refuses the origin.
#[test]
fn a_refused_part_refuses_the_origin() {
    let ctx = &registered_context();
    let both = union(ctx, [own_origin(ctx, 0), static_storage(ctx)]);
    let refused = try_replace_origins(ctx, both, &|part| match part.get(ctx) {
        OriginPayload::Binder(_) => Err("no origin".to_string()),
        _ => Ok(None),
    });
    assert_eq!(refused, Err("no origin".to_string()));
}

/// A mutability slot reads back from its argument, is another where they read
/// one parameter whatever its spelling, and holds with another only where both
/// do.
#[test]
fn a_mutability_slot_is_its_argument() {
    let ctx = &registered_context();
    let [known_imm, known_mut] = [false, true].map(OriginMutSlot::Known);
    let [m, renamed, x] =
        [(3, "m"), (3, "renamed"), (4, "x_is_mut")].map(|(slot, name)| deciding(ctx, slot, name));
    let both = m.and(ctx, &deciding(ctx, 4, "n")).expect("two `Bool`s");
    let unsolved = OriginMutSlot::unsolved(ctx);
    let slots = [&known_imm, &known_mut, &unsolved, &m, &renamed, &x, &both];
    for (at, slot) in slots.into_iter().enumerate() {
        assert_eq!(slot.is_unsolved(ctx), at == 2);
        assert_eq!(slot.reads_binder(ctx), (3..6).contains(&at));
        let argument = slot.argument(ctx);
        assert_eq!(
            OriginMutSlot::of_argument(ctx, argument).as_ref(),
            Some(slot)
        );
        for (other_at, other) in slots.into_iter().enumerate() {
            let same = at == other_at || [at, other_at].iter().all(|at| (3..5).contains(at));
            assert_eq!(slot.is_same(ctx, other), same, "{at} and {other_at}");
        }
        assert_eq!(slot.and(ctx, &known_mut).as_ref(), Some(slot), "{at}");
    }
    for slot in [&known_mut, &m, &both] {
        assert_eq!(slot.and(ctx, &known_imm).as_ref(), Some(&known_imm));
    }
    assert_eq!(m.and(ctx, &m).as_ref(), Some(&m));
    let mutable = held(ctx, crate::kgen::param::value::PayloadValue::Bool(true));
    assert_eq!(known_mut.argument(ctx), mutable);
}

/// The outer cast of a cast is the one that holds, as the pin compares casts,
/// a cast to an origin's own mutability is the origin, and an untracked origin
/// takes the mutability.
#[test]
fn a_cast_has_one_form() {
    let ctx = &registered_context();
    let cast = |origin, mutable| mut_cast(ctx, origin, OriginMutSlot::Known(mutable));
    let x = place(ctx, 1);
    let immutable = cast(x, false);
    let mutable = cast(immutable, true);
    assert_eq!(mutable, x);
    assert_eq!(immutable.uncast(ctx), x);
    assert_eq!(static_mutability(ctx, immutable), Some(false));
    let writable = cast(static_storage(ctx), true);
    assert_eq!(static_mutability(ctx, writable), Some(true));
    assert_eq!(cast(immutable, false), immutable);
    assert_eq!(cast(static_storage(ctx), false), static_storage(ctx));
    assert_eq!(cast(untracked(ctx, true), false), untracked(ctx, false));
    assert!(!coerces_to(ctx, mutable, immutable));
    assert!(!coerces_to(ctx, immutable, mutable));
}

/// A projection has its base's type, and a cast the one it casts to.
#[test]
fn a_projection_has_its_bases_type() {
    let ctx = &registered_context();
    let m = deciding(ctx, 1, "m");
    let o = binder_origin(
        ctx,
        &binder("g", 2, "o"),
        OriginType::get(ctx, m.clone()).into(),
    );
    let path = [field("a"), element(0), interior("tag"), PayloadSeg::Subtree];
    for (base, mutability) in [(place(ctx, 1), OriginMutSlot::Known(true)), (o, m.clone())] {
        let below = reprojected(ctx, base, &path);
        assert_ne!(below, base);
        assert_eq!(below.mutability(ctx), Some(mutability));
    }
    let cast = mut_cast(ctx, place(ctx, 1), m.clone());
    assert_eq!(cast.mutability(ctx), Some(m.clone()));
    assert_eq!(origin_of(ctx, o).ty(ctx), o.ty(ctx));
    let set = binder_origin(ctx, &binder("g", 3, "s"), OriginSetType::get(ctx).into());
    assert_eq!(set.mutability(ctx), None);
}

/// A union is as mutable as the `and` of its members, and unsolved where one
/// member's mutability is.
#[test]
fn a_union_is_as_mutable_as_its_members_together() {
    let ctx = &registered_context();
    let (known, m) = (OriginMutSlot::Known, deciding(ctx, 1, "m"));
    let of = |root, mutability| owner_origin(ctx, OwnerId(root), mutability);
    let unsolved = OriginMutSlot::unsolved(ctx);
    for (left, right, expected) in [
        (known(true), known(true), known(true)),
        (known(true), known(false), known(false)),
        (known(true), m.clone(), m.clone()),
        (known(false), m.clone(), known(false)),
        (m.clone(), m.clone(), m.clone()),
        (m, unsolved.clone(), unsolved),
    ] {
        let both = union(ctx, [of(1, left.clone()), of(2, right.clone())]);
        assert!(matches!(both.get(ctx), OriginPayload::Union(_)));
        assert_eq!(both.mutability(ctx).as_ref(), Some(&expected));
        assert_eq!(
            union(ctx, [of(1, right), of(2, left)]).mutability(ctx),
            Some(expected)
        );
    }
    let empty = stored_union(ctx, Vec::new());
    assert_eq!(empty.mutability(ctx), Some(known(true)));
}

/// A substitution of `m` reaches the type of an origin parameter it leaves,
/// `o: Origin[mut=m]`.
#[test]
fn a_substitution_rewrites_the_type_of_a_root() {
    let ctx = &registered_context();
    let (m, o) = (binder("g", 1, "m"), binder("g", 2, "o"));
    let open = OriginMutSlot::of_binder(ctx, &PayloadBinder::from_ref(&m));
    let at = |mutability| binder_origin(ctx, &o, OriginType::get(ctx, mutability).into());
    let below = |origin| reprojected(ctx, origin, &[field("a")]);
    let mut bound = ParameterEvaluator::new();
    let mutable = held(ctx, crate::kgen::param::value::PayloadValue::Bool(true));
    bound.set_decl_binding(&m.id.owner, m.id.slot as u64, mutable);
    let replaced = bound.rebound_origin(ctx, below(at(open)));
    assert_eq!(replaced, Ok(below(at(OriginMutSlot::Known(true)))));
}

/// The text of a reference's origin spells a cast where the reference is not as
/// mutable as the place, and reads back.
#[test]
fn a_reference_s_origin_spells_its_cast() {
    let mut ctx = registered_context();
    let x = place(&ctx, 1);
    for (mutable, spelled) in [
        (true, "Local(1) : lit.origin <Known(true)>"),
        (
            false,
            "MutCast(Local(1) : lit.origin <Known(true)>) : lit.origin <Known(false)>",
        ),
    ] {
        let typed = mut_cast(&ctx, x, OriginMutSlot::Known(mutable));
        assert_eq!(typed.disp(&ctx).to_string(), spelled);
        let parsed = parse_from_str(OriginKey::parser(()), &mut ctx, spelled);
        assert_eq!(parsed.expect("the text parses"), typed);
    }
}

/// A cast is the origin itself where that is as mutable, and one of the origin
/// below another cast.
#[test]
fn a_cast_is_of_an_origin_at_another_mutability() {
    let ctx = &registered_context();
    let known = OriginMutSlot::Known;
    let x = place(ctx, 1);
    let immutable = mut_cast(ctx, x, known(false));
    assert_eq!(mut_cast(ctx, x, known(true)), x);
    assert_eq!(mut_cast(ctx, immutable, known(false)), immutable);
    assert_eq!(mut_cast(ctx, immutable, known(true)), x);
    let symbolic = mut_cast(ctx, x, deciding(ctx, 1, "m"));
    assert_eq!(mut_cast(ctx, symbolic, known(false)), immutable);
    assert_eq!(symbolic.uncast(ctx), x);
    let retyped = mut_cast(ctx, untracked(ctx, true), known(false));
    assert_eq!(retyped, untracked(ctx, false));
}

/// A union casts each member to the `and` of their mutabilities, and a cast of
/// a union is one of each member, which is a cast of the union's where the
/// members alone would be more mutable.
#[test]
fn a_union_casts_its_members() {
    let ctx = &registered_context();
    let known = OriginMutSlot::Known;
    let cast = |origin| mut_cast(ctx, origin, known(false));
    let [x, z] = [1, 3].map(|root| place(ctx, root));
    let y = owner_origin(ctx, OwnerId(2), known(false));
    let mixed = union(ctx, [x, y]);
    assert_eq!(mixed, stored_union(ctx, vec![cast(x), y]));
    assert_eq!(mixed.mutability(ctx), Some(known(false)));
    assert_eq!(cast_parts(ctx, mixed), None);
    assert_eq!(union(ctx, [mixed, z]), union(ctx, [z, y, x]));

    let mutable = union(ctx, [x, z]);
    let immutable = cast(mutable);
    assert_eq!(immutable, stored_union(ctx, vec![cast(x), cast(z)]));
    assert_eq!(cast_parts(ctx, immutable), Some((mutable, known(false))));
    assert_eq!(immutable.uncast(ctx), mutable);
    assert_eq!(mut_cast(ctx, immutable, known(true)), mutable);

    // One storage at two mutabilities is one member.
    assert_eq!(union(ctx, [x, cast(x)]), cast(x));
}

/// A rewrite of a union casts what replaces a member to the mutability the new
/// members give the union, and keeps a cast of the union itself.
#[test]
fn a_replaced_member_takes_its_union_s_cast() {
    let ctx = &registered_context();
    let known = OriginMutSlot::Known;
    let [x, z] = [1, 3].map(|root| place(ctx, root));
    let y = owner_origin(ctx, OwnerId(2), known(false));
    let becoming = |from: OriginKey, to: OriginKey| {
        move |origin| replace_origins(ctx, origin, &|part| (part == from).then_some(to))
    };
    let mixed = union(ctx, [x, y]);
    assert_eq!(becoming(y, z)(mixed), union(ctx, [x, z]));
    assert_eq!(becoming(x, z)(mixed), union(ctx, [z, y]));
    let immutable = mut_cast(ctx, union(ctx, [x, z]), known(false));
    let expected = mut_cast(ctx, union(ctx, [x, place(ctx, 4)]), known(false));
    assert_eq!(becoming(z, place(ctx, 4))(immutable), expected);
}

/// A union is flat, in one order, holds an origin once, and absorbs what is
/// projected from a member. A capture set is ordered so too, and a write of an
/// origin takes the place of a read of it.
#[test]
fn a_union_and_a_capture_set_have_one_form() {
    let ctx = &registered_context();
    let [a, b, c] = [1, 2, 3].map(|root| place(ctx, root));
    let nested = union(ctx, [b, union(ctx, [a, b])]);
    assert_eq!(nested, union(ctx, [a, b]));
    assert!(matches!(nested.get(ctx), OriginPayload::Union(held) if *held == [a, b]));
    for base in [a, own_origin(ctx, 2)] {
        let [zeroth, first] = [0, 1].map(|index| reprojected(ctx, base, &[element(index)]));
        let deep = reprojected(ctx, base, &[element(0), element(1)]);
        assert_eq!(union(ctx, [zeroth, base]), base);
        assert_eq!(union(ctx, [deep, base]), base);
        let siblings = union(ctx, [zeroth, first]);
        assert!(matches!(siblings.get(ctx), OriginPayload::Union(held) if held.len() == 2));
    }
    let captures = [
        PayloadCapture::read(b),
        PayloadCapture::read(a),
        PayloadCapture::write(a),
        PayloadCapture::read(union(ctx, [c, a])),
    ];
    assert_eq!(
        PayloadCapture::canonical(ctx, captures),
        [
            PayloadCapture::write(a),
            PayloadCapture::read(b),
            PayloadCapture::read(c),
        ]
    );
}

/// Two elements are disjoint at two unequal known indices. One at a parameter
/// is disjoint from another only where the indices are unequal, whichever step
/// that is.
#[test]
fn elements_are_disjoint_where_an_index_is_unequal() {
    let ctx = &registered_context();
    let i = read(ctx, &binder("f", 0, "i"), named_types::int(ctx));
    let open = || PayloadSeg::Element(PayloadIndex::Expr(i));
    let x = place(ctx, 1);
    let conditions = |left: &[PayloadSeg], right: &[PayloadSeg]| {
        let [left, right] = [left, right].map(|path| reprojected(ctx, x, path));
        may_overlap(ctx, left, right).map(|unequal| unequal.len())
    };
    assert_eq!(conditions(&[element(0)], &[element(1)]), None);
    assert_eq!(conditions(&[element(0)], &[element(0)]), Some(0));
    assert_eq!(conditions(&[element(0)], &[]), Some(0));
    assert_eq!(conditions(&[element(0)], &[PayloadSeg::AnyIndex]), Some(0));
    assert_eq!(conditions(&[open()], &[element(0)]), Some(1));
    assert_eq!(conditions(&[open()], &[open()]), Some(0));
    let zeros = [element(0), element(0)];
    assert_eq!(conditions(&[open(), open()], &zeros), Some(2));
    let apart = [element(0), element(1)];
    assert_eq!(conditions(&[open(), element(0)], &apart), None);
    assert_eq!(may_overlap(ctx, x, place(ctx, 2)), None);
}

/// A field or an element at any depth is within its base, as upstream's
/// `isSpecializedOriginWithin` walks. An interior, a subtree, an index no
/// identity holds, a sibling, and an owner in its own field are not.
#[test]
fn a_projection_is_within_its_base() {
    let ctx = &registered_context();
    let x = place(ctx, 1);
    let below = |path: &[PayloadSeg]| reprojected(ctx, x, path);
    let within = |origin, root| is_specialized_within(ctx, origin, root);
    let a = below(&[field("a")]);
    for path in [
        vec![field("a")],
        vec![field("a"), field("b")],
        vec![element(0)],
        vec![field("t"), element(0)],
    ] {
        assert!(within(below(&path), x));
    }
    assert!(within(below(&[field("a"), field("b")]), a));
    let o = own_origin(ctx, 0);
    assert!(within(reprojected(ctx, o, &[element(0)]), o));
    for path in [
        vec![field("items"), interior("element")],
        vec![PayloadSeg::Subtree],
        vec![PayloadSeg::AnyIndex],
    ] {
        assert!(!within(below(&path), x));
    }
    assert!(!within(a, below(&[field("b")])));
    assert!(!within(a, place(ctx, 2)));
    assert!(!within(x, a));
}

/// A slot takes its own storage, a `_subtree` slot also the storage it
/// projects and never the reverse, and an unsafe-any slot any origin at least
/// as mutable.
#[test]
fn an_origin_converts_to_a_wider_one() {
    let ctx = &registered_context();
    let any = |mutable| any_origin(ctx, OriginMutSlot::Known(mutable));
    let o = own_origin(ctx, 0);
    let element = reprojected(ctx, o, &[interior("element")]);
    let subtree = |origin| reprojected(ctx, origin, &[PayloadSeg::Subtree]);
    assert!(coerces_to(ctx, o, subtree(o)));
    assert!(!coerces_to(ctx, subtree(o), o));
    assert!(!coerces_to(ctx, o, element));
    assert!(coerces_to(ctx, element, subtree(element)));
    assert!(!coerces_to(ctx, any(true), o));

    let typed = |origin, mutable| mut_cast(ctx, origin, OriginMutSlot::Known(mutable));
    let [x, y, z] = [1, 2, 3].map(|root| place(ctx, root));
    let both = union(ctx, [x, y]);
    let converts = |mutable, expected, slot| {
        provenance_coerces(ctx, typed(both, mutable), typed(expected, slot))
    };
    assert!(converts(true, both, true));
    assert!(converts(true, union(ctx, [x, y, z]), false));
    assert!(converts(true, any(false), false));
    assert!(converts(true, any(true), true));
    assert!(!converts(false, any(true), true));
    assert!(!converts(true, x, false));
}

/// A set holds each origin without its cast, a union by its members, in one
/// order and once each, as upstream's `OriginSetAttr::get` builds it.
#[test]
fn a_set_holds_its_origins_without_their_casts() {
    let ctx = &registered_context();
    let immutable = |origin| mut_cast(ctx, origin, OriginMutSlot::Known(false));
    let [x, y] = [1, 2].map(|root| place(ctx, root));
    let read = owner_origin(ctx, OwnerId(3), OriginMutSlot::Known(false));
    let set = |origins: &[OriginKey]| origin_set(ctx, origins.iter().copied());
    let held = |set: OriginKey| match set.get(ctx) {
        OriginPayload::Set(members) => members.clone(),
        other => panic!("`{}` is no set", form_name(other)),
    };
    assert_eq!(held(set(&[immutable(x)])), [x]);
    assert_eq!(set(&[x, y]), set(&[y, x]));
    assert_eq!(set(&[x, immutable(y), y, x]), set(&[x, y]));
    assert_eq!(set(&[union(ctx, [x, read])]), set(&[read, x]));
    assert_eq!(held(set(&[x, read])).len(), 2);
    assert_eq!(held(set(&[])), []);
    assert_eq!(
        source(ctx, set(&[x, y])).to_string().matches(", ").count(),
        1
    );
}

/// A set of one set is that set, and one of an unbound origin is unbound.
#[test]
fn a_set_of_a_set_is_that_set() {
    let ctx = &registered_context();
    let ty: TypeHandle = OriginSetType::get(ctx).into();
    let x = place(ctx, 1);
    let both = origin_set(ctx, [x, place(ctx, 2)]);
    assert_eq!(origin_set(ctx, [both]), both);
    assert_eq!(cast_to(ctx, both, ty), both);
    assert_eq!(cast_to(ctx, x, ty), origin_set(ctx, [x]));
    let binder = binder_origin(ctx, &binder("f", 0, "s"), ty);
    assert_eq!(origin_set(ctx, [binder]), binder);
    let unbound = origin_set(ctx, [x, samples::unbound(ctx)]);
    assert_eq!(unbound, unbound_origin(ctx, ty));
}

/// An unbound origin takes the type of the slot it is left for, and no pointer
/// holds it, nor a set.
#[test]
fn an_unbound_origin_takes_its_slots_type() {
    let ctx = &registered_context();
    let known = OriginMutSlot::Known(false);
    let unbound = mut_cast(ctx, samples::unbound(ctx), known.clone());
    assert_eq!(*unbound.get(ctx), OriginPayload::Unbound);
    assert_eq!(unbound.mutability(ctx), Some(known));
    let x = place(ctx, 1);
    let o = own_origin(ctx, 3);
    assert!(!is_held_by_pointer(ctx, unbound));
    assert!(!is_held_by_pointer(ctx, origin_set(ctx, [x])));
    for origin in [x, o, union(ctx, [x, o]), static_storage(ctx)] {
        assert!(is_held_by_pointer(ctx, origin));
    }
}
