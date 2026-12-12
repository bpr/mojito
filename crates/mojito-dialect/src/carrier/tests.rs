use super::*;
use mojito_ast::ast::InfixOp;
use mojito_types::origin::{CallableEnvironment, SigOrigin};
use mojito_types::param_expr::{MetaTy, ParamContext, ParamId, ParamRef};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{FuncTy, TransferEffect, TransferSet, TyArg, TyKind};
use pliron::parsable::parse_from_str;

fn context() -> Context {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    ctx
}

fn callable(transfers: TransferSet) -> Ty {
    TyKind::Func(Box::new(FuncTy {
        environment: CallableEnvironment::default(),
        params: vec![Ty::int()],
        names: vec!["x".to_string()],
        ret: Ty::int(),
        required: vec![true],
        variadic: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        raises: false,
        error: None,
        conventions: vec![None],
        ref_params: vec![None],
        ref_return: None,
        transfers,
    }))
    .into()
}

fn one_transfer() -> TransferSet {
    TransferSet(vec![TransferEffect {
        dest: SigOrigin::Self_,
        src: SigOrigin::Param(0),
        src_is_place: true,
        mutable: false,
    }])
}

/// `Int`, a type parameter, a decorated callable, and `Buf[n + 1]` each
/// print, parse in a fresh context, and decode to themselves.
#[test]
fn types_round_trip_through_print_and_parse() {
    let params = ParamContext::new();
    let n = params.register(ParamId::new("f", 0), "n", MetaTy::int());
    let one = params
        .constant(mojito_types::ct::CtValue::Int(1))
        .expect("constant");
    let sum = params.infix(InfixOp::Add, &n, &one).expect("sum");
    let types: [Ty; 4] = [
        Ty::int(),
        TyKind::Param {
            binder: ParamRef {
                id: ParamId::new("g", 0),
                name: "T".into(),
            },
            bounds: vec!["Copyable".to_string()],
            callable_bound: None,
            trait_param: None,
        }
        .into(),
        callable(one_transfer()),
        TyKind::Struct(SymbolRef::new("Buf"), vec![TyArg::Val(sum)]).into(),
    ];
    let source = context();
    for ty in types {
        let handle = MirTyType::handle(&source, &ty).expect("encodes");
        let text = handle.disp(&source).to_string();
        let mut target = context();
        let parsed = parse_from_str(TypeHandle::parser(()), &mut target, &text).expect("parses");
        assert_eq!(parsed.disp(&target).to_string(), text);
        let decoded = MirTyType::ty(&target, parsed).expect("decodes");
        assert_eq!(decoded, ty);
        assert_eq!(decoded.to_string(), ty.to_string());
    }
}

/// Two callables equal by `Ty` but decorated apart are two Pliron types.
#[test]
fn decorations_keep_types_apart() {
    let ctx = context();
    let plain = callable(TransferSet::default());
    let decorated = callable(one_transfer());
    assert_eq!(plain, decorated);
    let plain = MirTyType::handle(&ctx, &plain).expect("encodes");
    let decorated = MirTyType::handle(&ctx, &decorated).expect("encodes");
    assert_ne!(plain, decorated);
    let effects = |handle| match MirTyType::ty(&ctx, handle).expect("decodes").kind() {
        TyKind::Func(func) => func.transfers.0.len(),
        _ => unreachable!("a callable type"),
    };
    assert_eq!((effects(plain), effects(decorated)), (0, 1));
}

#[test]
fn carrier_rejects_bad_hex() {
    let mut ctx = context();
    for text in [
        r#"mojito.mir_ty <"zz">"#,
        r#"mojito.mir_ty <"0">"#,
        r#"mojito.mir_ty <"ff">"#,
    ] {
        assert!(
            parse_from_str(TypeHandle::parser(()), &mut ctx, text).is_err(),
            "{text} parsed"
        );
    }
}
