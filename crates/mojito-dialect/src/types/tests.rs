use super::*;
use mojito_types::origin::{CallableEnvironment, Mutability, Origin};
use mojito_types::param_expr::{MetaTy, ParamExpr, ParamId, ParamRef};
use mojito_types::types::LitOriginMut;
use mojito_types::types::{FuncTy, GenericFuncTy, TransferSet};
use pliron::parsable::{Parsable, parse_from_str};

/// At least one type of every kind, each slot both known and symbolic
/// where it has both.
pub(crate) fn samples(params: &ParamContext) -> Vec<Ty> {
    let n = binder_expr(params, 0, "n", MetaTy::int());
    let dt = binder_expr(params, 1, "dt", MetaTy::value(Ty::kgen_dtype()));
    let size = binder_expr(params, 2, "size", MetaTy::value(Ty::index()));
    let mutable = binder_expr(params, 3, "mut", MetaTy::bool());
    let t = param(binder("g", 0, "T"), None, None);
    let selection = params
        .select(vec![Ty::int(), Ty::bool()], &n)
        .expect("a selection");
    let simd = |dtype, width| -> Ty { TyKind::KgenSimd { dtype, width }.into() };
    vec![
        Ty::none(),
        Ty::never(),
        Ty::infer(),
        TyKind::Func(Box::new(func())).into(),
        TyKind::GenericFunc(Box::new(GenericFuncTy {
            decls: Vec::new(),
            func: func(),
        }))
        .into(),
        TyKind::Overload(vec![TyKind::Func(Box::new(func())).into()]).into(),
        t.clone(),
        param(
            binder("g", 1, "F"),
            Some(TyKind::Func(Box::new(func())).into()),
            Some(binder("g", 2, "Tr")),
        ),
        TyKind::Assoc {
            base: t.clone(),
            name: "Element".to_string(),
            args: Vec::new(),
        }
        .into(),
        TyKind::Assoc {
            base: t.clone(),
            name: "IteratorType".to_string(),
            args: vec![
                TyArg::Val(mutable.clone()),
                TyArg::Origin(Origin::SelfParam, OriginKind::Origin),
            ],
        }
        .into(),
        TyKind::Dependent(DependentType::Parameter(selection)).into(),
        Ty::self_type(),
        Ty::int(),
        TyKind::Struct(
            SymbolRef::new("P"),
            vec![
                TyArg::Ty(t.clone()),
                TyArg::Val(n),
                TyArg::Origin(Origin::Static, OriginKind::Origin),
                TyArg::Origin(Origin::Static, OriginKind::Set),
            ],
        )
        .into(),
        TyKind::ComptimeList(Ty::int()).into(),
        TyKind::ParamList(t.clone()).into(),
        TyKind::AnyTrait(vec!["Copyable".to_string(), "Movable".to_string()]).into(),
        TyKind::AnyStruct(Ty::int()).into(),
        TyKind::Trait(vec!["Copyable".to_string()]).into(),
        TyKind::TypeType.into(),
        TyKind::KgenString.into(),
        TyKind::PopIntLiteral.into(),
        TyKind::PopFloatLiteral.into(),
        TyKind::KgenDeferred.into(),
        TyKind::KgenTarget.into(),
        Ty::index(),
        Ty::i1(),
        Ty::ui8(),
        Ty::kgen_dtype(),
        simd(SimdDtype::Known(Dtype::Int32), SimdWidth::Known(4)),
        simd(SimdDtype::Expr(dt), SimdWidth::inferred(params)),
        TyKind::KgenAddressSimd {
            width: SimdWidth::Known(4),
        }
        .into(),
        Ty::generator(Vec::new(), Ty::int()),
        TyKind::Tuple(vec![Ty::int(), Ty::bool()]).into(),
        TyKind::PopArray {
            size: ArraySize::Known(3),
            element: Ty::int(),
        }
        .into(),
        TyKind::PopArray {
            size: ArraySize::Expr(size),
            element: t.clone(),
        }
        .into(),
        TyKind::LitOrigin(LitOriginMut::Known(true)).into(),
        TyKind::LitOrigin(LitOriginMut::Expr(mutable)).into(),
        TyKind::LitOriginSet.into(),
        TyKind::RuntimePack(vec![Ty::int(), Ty::bool()]).into(),
        TyKind::VariadicPack(Ty::int()).into(),
        TyKind::Variant(vec![Ty::int(), Ty::bool()]).into(),
        TyKind::KgenPointer {
            element: Ty::int(),
            address_space: AddressSpaceSlot::GENERIC,
        }
        .into(),
        TyKind::Ref(RefTy {
            referent: t.clone(),
            origin: Origin::Static,
            mutability: Mutability::param(binder("g", 3, "m")),
            address_space: AddressSpaceSlot::inferred(params),
        })
        .into(),
        TyKind::LitRefPack {
            elements: vec![Ty::int(), t],
            origin: Origin::Static,
            mutability: Mutability::Mutable,
        }
        .into(),
    ]
}

fn context() -> Context {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    ctx
}

/// Every [`TyKind`]'s name; a new kind fails to compile here until a
/// sample covers it.
fn kind_name(kind: &TyKind) -> &'static str {
    match kind {
        TyKind::None => "None",
        TyKind::Never => "Never",
        TyKind::Infer => "Infer",
        TyKind::Func(_) => "Func",
        TyKind::GenericFunc(_) => "GenericFunc",
        TyKind::Overload(_) => "Overload",
        TyKind::Param { .. } => "Param",
        TyKind::Assoc { .. } => "Assoc",
        TyKind::Dependent(_) => "Dependent",
        TyKind::SelfType => "SelfType",
        TyKind::Struct(..) => "Struct",
        TyKind::ComptimeList(_) => "ComptimeList",
        TyKind::ParamList(_) => "ParamList",
        TyKind::AnyTrait(_) => "AnyTrait",
        TyKind::AnyStruct(_) => "AnyStruct",
        TyKind::Trait(_) => "Trait",
        TyKind::TypeType => "TypeType",
        TyKind::KgenString => "KgenString",
        TyKind::PopIntLiteral => "PopIntLiteral",
        TyKind::PopFloatLiteral => "PopFloatLiteral",
        TyKind::KgenDeferred => "KgenDeferred",
        TyKind::KgenTarget => "KgenTarget",
        TyKind::Index => "Index",
        TyKind::I1 => "I1",
        TyKind::Ui8 => "Ui8",
        TyKind::KgenDtype => "KgenDtype",
        TyKind::KgenSimd { .. } => "KgenSimd",
        TyKind::KgenAddressSimd { .. } => "KgenAddressSimd",
        TyKind::Generator(_) => "Generator",
        TyKind::Tuple(_) => "Tuple",
        TyKind::PopArray { .. } => "PopArray",
        TyKind::LitOrigin(_) => "LitOrigin",
        TyKind::LitOriginSet => "LitOriginSet",
        TyKind::RuntimePack(_) => "RuntimePack",
        TyKind::VariadicPack(_) => "VariadicPack",
        TyKind::Variant(_) => "Variant",
        TyKind::KgenPointer { .. } => "KgenPointer",
        TyKind::Ref(_) => "Ref",
        TyKind::LitRefPack { .. } => "LitRefPack",
    }
}

const KINDS: usize = 39;

fn binder(owner: &str, slot: usize, name: &str) -> ParamRef {
    ParamRef {
        id: ParamId::new(owner, slot),
        name: name.into(),
    }
}

fn param(binder: ParamRef, callable_bound: Option<Ty>, trait_param: Option<ParamRef>) -> Ty {
    TyKind::Param {
        binder,
        bounds: vec!["Copyable".to_string(), "Movable".to_string()],
        callable_bound,
        trait_param: trait_param.map(Box::new),
    }
    .into()
}

fn func() -> FuncTy {
    FuncTy {
        environment: CallableEnvironment::default(),
        params: vec![Ty::int()],
        names: vec!["x".to_string()],
        ret: Ty::int(),
        required: vec![true],
        variadic: None,
        variadic_convention: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        raises: false,
        error: None,
        conventions: vec![None],
        ref_params: vec![None],
        ref_return: None,
        transfers: TransferSet::default(),
        defaults: None,
    }
}

fn binder_expr(params: &ParamContext, slot: usize, name: &str, meta: MetaTy) -> ParamExpr {
    params.register(ParamId::new("f", slot), name, meta)
}

#[test]
fn samples_cover_every_kind() {
    let params = ParamContext::new();
    let kinds: std::collections::BTreeSet<_> = samples(&params)
        .iter()
        .map(|ty| kind_name(ty.kind()))
        .collect();
    assert_eq!(kinds.len(), KINDS, "{kinds:?}");
}

/// Each sample imports, prints, parses back in a fresh context, and exports
/// to itself: equal, displayed the same, and re-imported to the handle it
/// parsed as.
#[test]
fn every_kind_round_trips_through_print_and_parse() {
    let params = ParamContext::new();
    let source = context();
    for ty in samples(&params) {
        if matches!(ty.kind(), TyKind::Overload(_)) {
            continue;
        }
        let handle = import_type(&source, &ty).unwrap_or_else(|error| panic!("`{ty}`: {error}"));
        assert_eq!(import_type(&source, &ty).expect("imports again"), handle);
        let text = handle.disp(&source).to_string();
        let mut target = context();
        let parsed = parse_from_str(TypeHandle::parser(()), &mut target, &text)
            .unwrap_or_else(|error| panic!("`{text}` does not parse: {error}"));
        assert_eq!(parsed.disp(&target).to_string(), text);
        let exported =
            export_type(&target, &ExportContext::from(params.clone()), parsed).expect("exports");
        assert_eq!(exported, ty, "{text}");
        assert_eq!(exported.to_string(), ty.to_string(), "{text}");
        assert_eq!(import_type(&target, &exported).expect("re-imports"), parsed);
    }
}

/// Every kind but `Overload` has a named type; an overload set is refused.
#[test]
fn only_an_overload_set_is_refused() {
    let params = ParamContext::new();
    let ctx = context();
    for ty in samples(&params) {
        let refused = import_type(&ctx, &ty).is_err();
        assert_eq!(refused, kind_name(ty.kind()) == "Overload", "`{ty}`");
    }
}

/// A binder's spelling is kept apart, though `ParamRef` equality leaves it
/// out.
#[test]
fn binder_spellings_are_two_types() {
    let ctx = context();
    let params = ParamContext::detached();
    let t = param(binder("g", 0, "T"), None, None);
    let u = param(binder("g", 0, "U"), None, None);
    assert_eq!(t, u);
    let (t, u) = (
        import_type(&ctx, &t).expect("imports"),
        import_type(&ctx, &u).expect("imports"),
    );
    assert_ne!(t, u);
    assert_eq!(
        export_type(&ctx, &ExportContext::from(params), u)
            .expect("exports")
            .to_string(),
        "U"
    );
}

#[test]
fn a_struct_metatype_of_a_trait_is_refused() {
    let ctx = context();
    let trait_ty: Ty = TyKind::Trait(vec!["Copyable".to_string()]).into();
    assert!(import_type(&ctx, &TyKind::AnyStruct(trait_ty).into()).is_err());
}

#[test]
fn export_refuses_a_foreign_type() {
    let ctx = context();
    let params = ParamContext::detached();
    for foreign in [
        IntegerType::get(&ctx, 32, Signedness::Signless).into(),
        pliron::builtin::types::FP32Type::get(&ctx).into(),
    ] {
        assert!(export_type(&ctx, &ExportContext::from(params.clone()), foreign).is_err());
    }
}

/// Every export of one handle is the one rebuilt type, whether asked for
/// alone or under another.
#[test]
fn a_type_exports_once() {
    let ctx = context();
    let params = ExportContext::default();
    let element: Ty = TyKind::Trait(vec!["Copyable".to_string()]).into();
    let outer: Ty = TyKind::ComptimeList(element.clone()).into();
    let outer = import_type(&ctx, &outer).expect("imports");
    let exported = export_type(&ctx, &params, outer).expect("exports");
    let held = params.types.borrow().len();
    let again = import_type(&ctx, &element).expect("imports");
    assert_eq!(export_type(&ctx, &params, again).expect("exports"), element);
    assert_eq!(
        export_type(&ctx, &params, outer).expect("exports"),
        exported
    );
    assert_eq!(held, 2);
    assert_eq!(params.types.borrow().len(), held);
}

/// A cast borrows: a type's guard, its argument's guard, and an import live
/// together, and a type is no other than its own.
#[test]
fn a_cast_borrows_the_type() {
    let ctx = context();
    let element: Ty = TyKind::Trait(vec!["Copyable".to_string()]).into();
    let outer: Ty = TyKind::Struct(SymbolRef::new("P"), vec![TyArg::Ty(element.clone())]).into();
    let handle = import_type(&ctx, &outer).expect("imports");
    let held = dyn_cast::<lit::StructType>(&ctx, handle).expect("a struct");
    let [PayloadTyArg::Ty(argument)] = held.args.as_slice() else {
        panic!("one type argument");
    };
    let bounds = dyn_cast::<lit::TraitType>(&ctx, *argument).expect("a trait");
    let nested: Ty = TyKind::ComptimeList(outer).into();
    let nested = import_type(&ctx, &nested).expect("imports under the guards");
    assert_eq!(bounds.0, ["Copyable"]);
    assert_eq!(held.symbol, "P");
    assert!(isa::<mojito::ComptimeListType>(&ctx, nested));
    assert!(!isa::<lit::StructType>(&ctx, nested));
    assert!(dyn_cast::<lit::TraitType>(&ctx, handle).is_none());
}
