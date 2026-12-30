use std::collections::BTreeSet;
use std::fmt::Write as _;

use expect_test::expect_file;
use mojito_ast::ast::Dtype;
use mojito_symbol::symbol::TypeKey;

use super::*;
use crate::kgen::func::{FnEffects, FuncSignature};
use crate::kgen::param::PayloadNode;
use crate::kgen::param::binder::ParamRef;
use crate::kgen::param::struct_value::apply;
use crate::kgen::param::value::constant;
use crate::kgen::param_list::Parameter;
use crate::kgen::types::{SimdDtypeSlot, SimdType, SimdWidthSlot};
use crate::lit::application::{pointer_over, vector as vector_type};
use crate::lit::origin::TypedOrigin;
use crate::lit::types::OriginMutSlot;
use crate::named_types;
use crate::registered_context;
use crate::samples::{
    self, applied, binder, function_of, held, list, origin_argument, own_origin, plain, read,
    signature, type_param, type_read,
};
use crate::types::PayloadDtype;

/// `def(tys…) thin`, a collector of each of `variadic` and `keywords`.
fn takes(
    ctx: &Context,
    tys: &[TypeHandle],
    variadic: Option<TypeHandle>,
    keywords: Option<TypeHandle>,
) -> TypeHandle {
    let collector = |ty| (ty, PayloadConvention::Unspelled);
    let signature = FuncSignature {
        variadic: variadic.map(collector),
        kw_variadic: keywords.map(collector),
        ..signature(tys, named_types::none_type(ctx))
    };
    function_of(ctx, signature)
}

/// Each name `ty` takes a part in: its member table's, its instance's, that of
/// the instance a struct over it is, and the `__call__` of a function over it.
fn names(ctx: &Context, text: &mut String, ty: TypeHandle) {
    let int = named_types::int(ctx);
    writeln!(text, "# {}", source(ctx, ty)).expect("writes");
    if let Some(table) = member_table_name(ctx, ty) {
        writeln!(text, "table {table}").expect("writes");
    }
    for argument in [ty, applied(ctx, "Holder", vec![PayloadTyArg::Ty(ty)])] {
        let instance = instance_symbol(ctx, "W", &[PayloadTyArg::Ty(argument)]);
        writeln!(text, "{instance}").expect("writes");
    }
    for called in [
        takes(ctx, &[ty, int], None, None),
        takes(ctx, &[int], Some(ty), None),
        takes(ctx, &[], None, Some(ty)),
        ty,
    ] {
        let requirement = requirement_target(ctx, called);
        if let Some(requirement) = &requirement {
            writeln!(text, "{requirement}").expect("writes");
        }
        let target = contract_target(ctx, called);
        if target != requirement {
            let target = target.as_deref().unwrap_or("by no name");
            writeln!(text, "called {target}").expect("writes");
        }
    }
}

#[test]
fn types_are_named() {
    let mut ctx = registered_context();
    let mut text = String::new();
    for sample in samples::every_type(&mut ctx) {
        names(&ctx, &mut text, sample.node);
    }
    expect_file!["tests/types.txt"].assert_eq(&text);
}

/// Each parameter alone, inside an associated type, and as the element of a
/// list.
#[test]
fn parameters_are_named() {
    let mut ctx = registered_context();
    let params = samples::params(&mut ctx);
    let ctx = &ctx;
    let mut text = String::new();
    for sample in params {
        writeln!(text, "# {}", sample.spelling).expect("writes");
        let body = ParamTypeBody::Assoc {
            base: named_types::int(ctx),
            name: "Element".to_string(),
            args: vec![PayloadTyArg::Val(sample.node)],
        };
        let member = PayloadTyArg::Ty(ParamType::get(ctx, body).into());
        let list = sample.node.value(ctx).map(|value| {
            let list = PayloadValue::Tuple(vec![value.clone()]);
            let node = PayloadNode::Constant(list);
            PayloadTyArg::Val(samples::stored(ctx, sample.node.ty(ctx), node))
        });
        for argument in [PayloadTyArg::Val(sample.node), member]
            .into_iter()
            .chain(list)
        {
            let instance = instance_symbol(ctx, "W", &[argument]);
            writeln!(text, "{instance}").expect("writes");
        }
    }
    expect_file!["tests/parameters.txt"].assert_eq(&text);
}

#[test]
fn a_vector_an_address_and_a_text_are_named() {
    let ctx = &registered_context();
    let int = named_types::int(ctx);
    let width = read(ctx, &binder("f", 0, "w"), named_types::simd_length(ctx));
    let space = read(ctx, &binder("f", 1, "a"), named_types::address_space(ctx));
    let one = || vec![PayloadTyArg::Ty(int)];
    let mut tys = vec![
        plain(ctx, LangItem::String.linked()),
        applied(ctx, "W$mono$TInt", one()),
        applied(ctx, "A-B", one()),
        named_types::string_literal_of(ctx, "a\nb".to_string()),
        named_types::string_literal_of(ctx, "(a) b".to_string()),
        SimdType::get(ctx, SimdWidthSlot::Known(1), SimdDtypeSlot::Address).into(),
    ];
    for dtype in [Dtype::Int, Dtype::Bool, Dtype::Float32, Dtype::UInt] {
        let dtype = SimdDtypeSlot::Known(PayloadDtype(dtype));
        tys.push(SimdType::get(ctx, SimdWidthSlot::Known(1), dtype.clone()).into());
        for width in [
            SimdWidthSlot::Known(1),
            SimdWidthSlot::Known(4),
            SimdWidthSlot::Expr(width),
        ] {
            tys.push(vector_type(ctx, &dtype, &width).expect("a vector"));
        }
    }
    let deciding = PayloadBinder::from_ref(&binder("f", 2, "m"));
    let text = named_types::string_literal_of(ctx, "x".to_string());
    for slot in [
        OriginMutSlot::Known(true),
        OriginMutSlot::Known(false),
        OriginMutSlot::of_binder(ctx, &deciding),
    ] {
        for space in [
            PayloadAddressSpace::Known(0),
            PayloadAddressSpace::Known(3),
            PayloadAddressSpace::Expr(space),
        ] {
            let over = |referent| {
                let origin = TypedOrigin::new(ctx, own_origin(ctx, 4), slot.clone());
                RefType::get(ctx, referent, origin, space.clone())
            };
            tys.push(over(text).into());
            tys.push(pointer_over(ctx, &over(int).deref(ctx)).expect("a pointer"));
        }
    }
    let mut text = String::new();
    for ty in tys {
        names(ctx, &mut text, ty);
    }
    expect_file!["tests/vectors.txt"].assert_eq(&text);
}

/// An instance over an application keyed unevaluated is not one over a value
/// whose text is the application's.
#[test]
fn an_unevaluated_application_is_named_apart_from_a_value_spelled_alike() {
    let ctx = &registered_context();
    let int = named_types::int(ctx);
    let three = constant(ctx, int, PayloadValue::Int(3));
    let application = apply(ctx, "h", vec![three], int);
    let text = source(ctx, application).to_string();
    let alike = constant(ctx, int, PayloadValue::MlirAttr(text.clone()));
    assert_eq!(source(ctx, alike).to_string(), text);
    let instance = |key| instance_symbol(ctx, "S", &[PayloadTyArg::Val(key)]);
    assert_ne!(instance(application), instance(alike));
}

/// A method's parameter of its struct's own type is `Self` whatever origin a
/// struct names, but a pointer at another origin is no `Self`, so
/// `Pointer.__eq__`'s two overloads are two symbols.
#[test]
fn a_parameter_of_the_enclosing_type_is_self() {
    let ctx = &registered_context();
    let pointer = |number, slot| {
        let origin = TypedOrigin::new(ctx, own_origin(ctx, number), slot);
        let held = RefType::get(
            ctx,
            named_types::int(ctx),
            origin,
            PayloadAddressSpace::GENERIC,
        );
        pointer_over(ctx, &held.deref(ctx)).expect("a pointer")
    };
    let view = |number, mutable| {
        let mutable = PayloadTyArg::Val(held(ctx, PayloadValue::Bool(mutable)));
        applied(
            ctx,
            "View",
            vec![mutable, origin_argument(ctx, own_origin(ctx, number))],
        )
    };
    let deciding = |slot| {
        let binder = PayloadBinder::from_ref(&binder("f", slot, "m"));
        OriginMutSlot::of_binder(ctx, &binder)
    };
    for (receiver, ty, is_self) in [
        (pointer(1, deciding(0)), pointer(1, deciding(0)), true),
        (pointer(1, deciding(0)), pointer(2, deciding(3)), false),
        (pointer(1, deciding(0)), pointer(2, deciding(0)), false),
        (view(1, false), view(2, false), true),
        (view(1, false), view(2, true), false),
    ] {
        let key = TypeKey::of(&HandleForm(ctx), &ty, Some(&receiver));
        let [receiver, ty] = [receiver, ty].map(|ty| source(ctx, ty));
        assert_eq!(key.as_str() == "Self", is_self, "`{ty}` in `{receiver}`");
    }
}

/// A generic contract's requirement is spelled over its parameters' slots: a
/// type, a pack and the elements of its list, a value, and one bounded by a
/// callable over those before it.
#[test]
fn a_generic_contract_is_named_over_its_slots() {
    let ctx = &registered_context();
    let int = named_types::int(ctx);
    let copyable = ["Copyable"];
    let bounded_by = |binder: &ParamRef, bound| -> TypeHandle {
        let body = ParamTypeBody::Binder {
            binder: PayloadBinder::from_ref(binder),
            bounds: vec!["Copyable".to_string()],
            callable_bound: Some(bound),
            trait_param: None,
        };
        ParamType::get(ctx, body).into()
    };
    let (t, n, f, ts) = (
        binder("f", 0, "T"),
        binder("f", 1, "n"),
        binder("f", 2, "F"),
        binder("f", 3, "*Ts"),
    );
    let element = type_read(ctx, &t, &copyable);
    let visitor = takes(ctx, &[element], None, None);
    let bounded = bounded_by(&f, visitor);
    let pack = type_read(ctx, &ts, &copyable);
    let count = read(ctx, &n, int);
    let declared = || {
        let mut visited = type_param(ctx, &f, &copyable);
        if let DeclExtra::Type { callable_bound, .. } = &mut visited.decl {
            *callable_bound = OptionalType::Some(visitor);
        }
        let mut spread = type_param(ctx, &ts, &copyable);
        spread.pog.variadic = VariadicKind::PackVararg;
        let first = type_param(ctx, &t, &copyable);
        list(ctx, [first, Parameter::of_value(&n, int), visited, spread])
    };
    let arguments = vec![PayloadTyArg::Ty(element), PayloadTyArg::Val(count)];
    let sized = applied(ctx, "Array", arguments);
    let elements = VariadicPackType::get(ctx, pack).into();
    let mut text = String::new();
    for func in [
        takes(ctx, &[sized, bounded], None, None),
        takes(ctx, &[sized], Some(pack), None),
        takes(ctx, &[elements], None, Some(bounded)),
    ] {
        let generic = declared().over(ctx, func);
        names(ctx, &mut text, bounded_by(&binder("f", 9, "G"), generic));
        names(ctx, &mut text, generic);
    }
    expect_file!["tests/generic_contracts.txt"].assert_eq(&text);
}

/// A function's inflated struct is one for each signature: whichever
/// declaration owns and spells the signature's own binders, but apart for each
/// enclosing binder it names and each error it types.
#[test]
fn an_inflated_function_is_named_by_its_signature() {
    let ctx = &registered_context();
    let int = named_types::int(ctx);
    let read = |owner, slot, name| type_read(ctx, &binder(owner, slot, name), &["Copyable"]);
    let over = |tys: &[TypeHandle]| takes(ctx, tys, None, None);
    let generic = |owner, name| {
        let declared = type_param(ctx, &binder(owner, 0, name), &["Copyable"]);
        list(ctx, [declared]).over(ctx, over(&[read(owner, 0, name)]))
    };
    let raising = |error| {
        let effects = FnEffects {
            throws: true,
            refresult: false,
        };
        let signature = FuncSignature {
            effects,
            error,
            ..signature(&[int], named_types::none_type(ctx))
        };
        function_of(ctx, signature)
    };
    let name = |ty: &TypeHandle| inflated_function_name(ctx, *ty);
    assert_eq!(name(&generic("f", "T")), name(&generic("g", "U")));
    let two_owners = [read("Holder", 0, "T"), read("Holder.map", 1, "U")];
    let apart = [
        over(&[int]),
        generic("f", "T"),
        over(&two_owners),
        over(&[two_owners[0], read("Holder.fold", 1, "U")]),
        over(&[read("Other", 0, "T"), two_owners[1]]),
        raising(None),
        raising(Some(plain(ctx, "Failure"))),
        raising(Some(plain(ctx, "Timeout"))),
    ];
    let names: BTreeSet<String> = apart.iter().map(name).collect();
    assert_eq!(names.len(), apart.len());
}
