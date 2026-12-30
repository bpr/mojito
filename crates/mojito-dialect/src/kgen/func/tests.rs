use pliron::r#type::TypeHandle;

use super::{FuncSignature, PayloadConvention};
use crate::kgen::param::generator::{body_of, signature_of};
use crate::kgen::pog::PogDefault;
use crate::kgen::types::FuncType;
use crate::kgen::utils::function;
use crate::lit::application::application;
use crate::lit::type_decl_info::is_parametric_function;
use crate::lit::types::{OriginMutSlot, RefType};
use crate::named_types;
use crate::registered_context;
use crate::samples::{self, binder, function_of, list, origin_param, signature, type_param};
use crate::types::{PayloadTyArg, isa};

/// A generic function over origin binders alone stays a runtime function.
#[test]
fn an_origin_only_generic_function_stays_a_runtime_function() {
    let ctx = &registered_context();
    let int = named_types::int(ctx);
    let func = samples::function(ctx, &[int], int);
    let o = origin_param(ctx, &binder("g", 0, "o"), 0, OriginMutSlot::Known(true));
    let of_origin = list(ctx, [o.clone()]).over(ctx, func);
    assert!(function(ctx, of_origin).is_some() && !is_parametric_function(ctx, of_origin));
    let t = type_param(ctx, &binder("g", 1, "T"), &[]);
    let of_type = list(ctx, [o, t]).over(ctx, func);
    assert!(function(ctx, of_type).is_some() && is_parametric_function(ctx, of_type));
}

/// A generator that yields a function and a generic function are two types, the
/// first over a generator of no parameters.
#[test]
fn a_generator_over_a_function_type_is_no_generic_function() {
    let ctx = &registered_context();
    let int = named_types::int(ctx);
    let func = samples::function(ctx, &[int], int);
    let declared = || list(ctx, [type_param(ctx, &binder("g", 0, "T"), &["Copyable"])]);
    let yields = declared().over(ctx, body_of(ctx, func).expect("a body"));
    let body = signature_of(ctx, yields).expect("a generator").body;
    let inner = signature_of(ctx, body).expect("a generator of no parameters");
    assert!(inner.decls.is_empty() && isa::<FuncType>(ctx, inner.body));
    assert_eq!(inner.body, func);
    assert!(function(ctx, yields).is_none());

    let generic = declared().over(ctx, func);
    assert_ne!(yields, generic);
    assert!(function(ctx, generic).is_some());
}

/// Each shape the type does not keep is refused.
#[test]
fn shapes_the_type_does_not_keep_are_refused() {
    let ctx = &registered_context();
    let int = named_types::int(ctx);
    let mutations: [fn(&mut FuncSignature, TypeHandle); 7] = [
        |it, _| it.positional_only = Some(0),
        |it, _| it.effects.refresult = true,
        |it, _| it.arguments[0].convention = PayloadConvention::Ref,
        |it, _| it.positional_only = Some(3),
        |it, _| it.keyword_only = Some(2),
        |it, _| (it.positional_only, it.keyword_only) = (Some(2), Some(1)),
        |it, error| it.error = Some(error),
    ];
    let error = application(ctx, "Error", Vec::new());
    assert!(signature(&[int; 2], int).build(ctx).is_ok());
    for (at, mutate) in mutations.into_iter().enumerate() {
        let mut signature = signature(&[int; 2], int);
        mutate(&mut signature, error);
        assert!(signature.build(ctx).is_err(), "{at}");
    }
}

/// A rewrite reaches each type of a signature, a declared default's among them.
#[test]
fn a_signature_is_rewritten() {
    let ctx = &registered_context();
    let (int, bool) = (named_types::int(ctx), named_types::bool(ctx));
    let reference = RefType::implicit(ctx, int, 0, false);
    let error = application(ctx, "Error", Vec::new());
    let over = |ty: TypeHandle| {
        let mut over = signature(&[ty, reference, ty], ty);
        over.arguments[2].default = PogDefault::Declared {
            symbol: "f".to_string(),
            arguments: vec![
                PayloadTyArg::Ty(ty),
                PayloadTyArg::Val(samples::int(ctx, 3)),
            ],
        };
        over.variadic = Some((ty, PayloadConvention::OwnedInMem));
        over.kw_variadic = Some((ty, PayloadConvention::Unspelled));
        over.effects.throws = true;
        over.error = Some(error);
        over.origins.implicit_origins = 1;
        function_of(ctx, over)
    };
    let rewritten = function(ctx, over(int))
        .expect("a function")
        .try_map_types(ctx, |ty| {
            Ok::<_, std::convert::Infallible>(if ty == int { bool } else { ty })
        });
    assert_eq!(rewritten, Ok(over(bool)));
}
