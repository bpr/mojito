use mojito_types::ct::CtValue;
use mojito_types::origin::{
    Mutability, Origin, OriginParamId, OriginPlace, OriginSeg, OwnerId, RefTy,
};
use mojito_types::param_expr::{MetaTy, ParamContext, ParamExpr, ParamId, ParamKind, ParamRef};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    AddressSpaceSlot, LitOriginMut, OriginKind, ParamDecl, SimdDtype, SimdWidth, Ty, TyArg, TyKind,
    address_space_ty, kgen_simd_ty, simd_length_ty, simd_ty_from_slots,
};

use super::*;
use crate::reflected_names::unqualified_type_name;
use crate::types::{import_ty_args, import_type};

fn context() -> Context {
    let mut ctx = Context::new();
    crate::register(&mut ctx).expect("registers");
    ctx
}

fn binder(params: &ParamContext, slot: usize, name: &str, meta: MetaTy) -> ParamExpr {
    params.decl_ref(ParamId::new("f", slot), name, meta)
}

/// Each type but an overload set, which has no handle, shows as its `Ty` does.
fn assert_types(ctx: &Context, tys: impl IntoIterator<Item = Ty>) {
    for ty in tys {
        if matches!(ty.kind(), TyKind::Overload(_)) {
            continue;
        }
        let handle =
            import_type(ctx, &ty).unwrap_or_else(|error| panic!("imports `{ty}`: {error}"));
        assert_eq!(source(ctx, handle).to_string(), ty.to_string());
    }
}

/// Each parameter shows as its `ParamExpr` does, and its type as its meta-type.
fn assert_parameters(ctx: &Context, exprs: impl IntoIterator<Item = ParamExpr>) {
    for expr in exprs {
        let [PayloadTyArg::Val(key)] = import_ty_args(ctx, &[TyArg::Val(expr.clone())])
            .unwrap_or_else(|error| panic!("imports `{expr}`: {error}"))[..]
        else {
            panic!("`{expr}` is a value");
        };
        assert_eq!(source(ctx, key).to_string(), expr.to_string());
        let argument = PayloadTyArg::Val(key);
        assert_eq!(
            source(ctx, &argument).to_string(),
            TyArg::Val(expr.clone()).to_string()
        );
        assert_eq!(
            source(ctx, ParameterType(key.get(ctx).ty)).to_string(),
            expr.meta().to_string()
        );
    }
}

/// One operand of each type an operator's spelling turns on.
fn operands(params: &ParamContext) -> Vec<ParamExpr> {
    let storage = |base: &ParamExpr, dtype| {
        let base = base.clone();
        let name = MLIR_VALUE_FIELD.to_string();
        let ty = MetaTy::value(kgen_simd_ty(dtype, 1));
        params.decode(ty, ParamKind::Field { base, name })
    };
    let n = binder(params, 0, "n", MetaTy::int());
    let b = binder(params, 1, "b", MetaTy::bool());
    let i = binder(params, 2, "i", MetaTy::value(Ty::index()));
    let held = storage(&n, Dtype::Int);
    let cast = |held: &ParamExpr| {
        let kind = ParamKind::Op {
            op: ParamOp::CastToBuiltin,
            operands: vec![held.clone()],
        };
        params.decode(MetaTy::value(Ty::index()), kind)
    };
    vec![
        storage(&b, Dtype::Bool),
        cast(&held),
        held,
        n,
        b,
        i,
        binder(params, 3, "bit", MetaTy::value(Ty::i1())),
        binder(params, 4, "byte", MetaTy::value(Ty::ui8())),
        binder(params, 5, "s", MetaTy::value(kgen_simd_ty(Dtype::UInt8, 1))),
        params.boolean(true),
        params.constant(CtValue::Int(-3)).expect("a constant"),
    ]
}

#[test]
fn every_type_shows_as_the_check_shows_it() {
    let params = ParamContext::shared();
    let ctx = context();
    assert_types(&ctx, crate::types::tests::samples(&params));
    assert_types(&ctx, crate::kgen::func::tests::samples(&params));
}

#[test]
fn every_parameter_shows_as_the_check_shows_it() {
    let params = ParamContext::shared();
    let ctx = context();
    assert_parameters(&ctx, crate::kgen::param::tests::samples(&params));
    let values = crate::kgen::param::tests::samples(&params);
    let nested = values
        .iter()
        .filter_map(ParamExpr::as_constant)
        .map(|value| {
            let value = CtValue::StoreToMem(Box::new(CtValue::Tuple(vec![value.clone()])));
            params.decode(MetaTy::Type, ParamKind::Constant(value))
        });
    assert_parameters(&ctx, nested);
}

/// Every operator over every operand, canonical or not, alone and as the
/// operand of another.
#[test]
fn every_operator_shows_as_the_check_shows_it() {
    let params = ParamContext::shared();
    let ctx = context();
    let operands = operands(&params);
    let node = |op, meta: &MetaTy, operands: Vec<ParamExpr>| {
        params.decode(meta.clone(), ParamKind::Op { op, operands })
    };
    for op in ParamOp::ALL.iter().copied() {
        let accepted = |count| op.accepts_arity(count);
        for (position, first) in operands.iter().enumerate() {
            let second = &operands[(position + 3) % operands.len()];
            let mut nodes = Vec::new();
            if accepted(1) {
                nodes.push(node(op, first.meta(), vec![first.clone()]));
            }
            if accepted(2) {
                nodes.push(node(op, first.meta(), vec![first.clone(), second.clone()]));
                nodes.push(node(op, first.meta(), vec![second.clone(), first.clone()]));
            }
            if accepted(3) {
                for third in [first, second, &operands[0]] {
                    let each = vec![first.clone(), second.clone(), third.clone()];
                    nodes.push(node(op, first.meta(), each));
                }
            }
            for inner in nodes {
                let within = [ParamOp::Add, ParamOp::Mul, ParamOp::Neg, ParamOp::BoolAnd]
                    .into_iter()
                    .map(|outer| {
                        let each = match outer {
                            ParamOp::Neg => vec![inner.clone()],
                            _ => vec![first.clone(), inner.clone()],
                        };
                        node(outer, inner.meta(), each)
                    });
                assert_parameters(&ctx, within.chain([inner.clone()]));
            }
        }
    }
}

#[test]
fn an_application_shows_the_source_that_spells_it() {
    let params = ParamContext::shared();
    let ctx = context();
    let n = binder(&params, 0, "n", MetaTy::int());
    let k = binder(&params, 1, "k", MetaTy::int());
    let t = binder(&params, 2, "T", MetaTy::Type);
    let mutable = binder(&params, 3, "$self_is_mut", MetaTy::bool());
    let space = params.value_argument(mojito_types::types::address_space_value(3));
    let list = params.value_argument(ParamDecl::type_list_value());
    let int = params.type_shape(Ty::int());
    let functions = [
        "S.__add__$ov$Int",
        "S.__radd__",
        "S.__neg__",
        "S.__invert__",
        "S.__getitem__",
        "S.__getitem_param__$ov$1",
        "S.__init__$2",
        "$comptime$S.__init__$c0",
        "f",
        SCALAR_FROM_STORAGE_FUNCTION,
    ];
    let arguments = [
        vec![],
        vec![n.clone()],
        vec![n.clone(), k.clone()],
        vec![mutable, n.clone(), k.clone()],
        vec![params.boolean(false), space, n.clone(), k.clone()],
        vec![int, t, n, list, k],
    ];
    for function in functions {
        for arguments in &arguments {
            let applied = params.apply(function, arguments, MetaTy::int());
            let storage = MetaTy::value(kgen_simd_ty(Dtype::Int, 1));
            let held = params.decode(
                MetaTy::int(),
                ParamKind::StructValue {
                    fields: vec![(
                        MLIR_VALUE_FIELD.to_string(),
                        binder(&params, 5, "s", storage),
                    )],
                    spelling: mojito_types::param_expr::Spelling(applied.clone()),
                },
            );
            assert_parameters(&ctx, [applied, held]);
        }
    }
    let of_index = params
        .int_of_index(&binder(&params, 6, "i", MetaTy::value(Ty::index())))
        .expect("an Int");
    assert_eq!(of_index.to_string(), "Int(mlir_value=i)");
    assert_parameters(&ctx, [of_index]);
}

#[test]
fn a_vector_and_a_pack_show_their_arguments() {
    let params = ParamContext::shared();
    let ctx = context();
    let n = binder(&params, 0, "n", MetaTy::int());
    let width = binder(&params, 1, "w", MetaTy::value(simd_length_ty()));
    let dtype = binder(
        &params,
        2,
        "dt",
        MetaTy::of_value(&mojito_types::types::dtype_value(Dtype::Int)),
    );
    let converted = mojito_types::types::simd_length_converted(&params, "SIMDLength.__init__", &n)
        .expect("a length");
    let dtypes = [
        SimdDtype::Known(Dtype::Int),
        SimdDtype::Known(Dtype::Bool),
        SimdDtype::Known(Dtype::Float32),
        SimdDtype::Expr(dtype),
    ];
    for dtype in dtypes {
        for width in [
            SimdWidth::Known(1),
            SimdWidth::Known(4),
            SimdWidth::Expr(width.clone()),
            SimdWidth::Expr(converted.clone()),
        ] {
            let vector = simd_ty_from_slots(dtype.clone(), width.clone()).expect("a vector");
            let storage = TyKind::KgenSimd {
                dtype: dtype.clone(),
                width: width.clone(),
            };
            let address = TyKind::KgenAddressSimd { width };
            assert_types(&ctx, [vector, storage.into(), address.into()]);
        }
    }
    let types = [CtValue::Type(Ty::int()), CtValue::Type(Ty::bool())];
    let list = TyArg::value(CtValue::Tuple(types.to_vec()));
    let visible = TyArg::value(ParamDecl::type_list_value());
    let literal = TyArg::value(CtValue::PopFloatLiteral(
        mojito_common::literal::FloatLiteral::parse_exact("1/3").expect("a rational"),
    ));
    let applied = |name: &str, args: &[&TyArg]| -> Ty {
        let args = args.iter().map(|arg| (*arg).clone()).collect();
        TyKind::Struct(mojito_types::symbol_ref::SymbolRef::new(name), args).into()
    };
    assert_types(
        &ctx,
        [
            applied("P", &[&list, &visible, &TyArg::Ty(Ty::int())]),
            applied("P", &[&visible]),
            applied(LangItem::FloatLiteral.linked(), &[&literal]),
            applied(LangItem::String.linked(), &[]),
            Ty::string_literal_of("a\"b"),
        ],
    );
}

/// Every origin alone, held by a pointer and a reference at each mutability
/// and address space, and captured.
#[test]
fn every_origin_shows_as_the_check_shows_it() {
    let params = ParamContext::shared();
    let ctx = context();
    let id = ParamId::new("f", 7);
    let deciding = ParamRef {
        id,
        name: "m".into(),
    };
    let space = binder(&params, 8, "a", MetaTy::value(address_space_ty()));
    for origin in crate::lit::origin::tests::samples(&params) {
        let argument = [TyArg::Origin(origin.clone(), OriginKind::Origin)];
        let imported = import_ty_args(&ctx, &argument).expect("imports");
        assert_eq!(source(&ctx, &imported[0]).to_string(), origin.to_string());
        for mutability in [
            Mutability::Mutable,
            Mutability::Immutable,
            Mutability::param(deciding.clone()),
        ] {
            for address_space in [
                AddressSpaceSlot::Known(0),
                AddressSpaceSlot::Known(3),
                AddressSpaceSlot::Known(9),
                AddressSpaceSlot::Expr(space.clone()),
            ] {
                let pack = TyKind::LitRefPack {
                    elements: vec![Ty::int(), Ty::bool()],
                    origin: origin.clone(),
                    mutability: mutability.clone(),
                };
                let raw = TyKind::KgenPointer {
                    element: Ty::int(),
                    address_space: address_space.clone(),
                };
                let reference = RefTy {
                    referent: Ty::int(),
                    origin: origin.clone(),
                    mutability: mutability.clone(),
                    address_space: address_space.clone(),
                };
                let pointer = Ty::pointer(Ty::int(), origin.clone(), &mutability, address_space);
                assert_types(
                    &ctx,
                    [
                        pointer,
                        pack.into(),
                        raw.into(),
                        TyKind::Ref(reference).into(),
                    ],
                );
            }
        }
    }
}

/// A pass has no declaration to read a closure's trait from, so its printer
/// shows the storage struct's own symbol. A struct applied to a type is no
/// closure's storage.
#[test]
fn a_closures_storage_shows_as_its_trait_to_a_diagnostic_alone() {
    let ctx = context();
    let contract: TypeHandle = kgen::NeverType::get(&ctx).into();
    let closure_trait = |_: &Context, symbol: &str| (symbol == "storage").then_some(contract);
    let diagnostic = PrinterContext::with_declarations(&ctx, &closure_trait);
    let shown = |symbol: &str, arguments: Vec<TyArg>| {
        let ty = TyKind::Struct(SymbolRef::new(symbol), arguments).into();
        let handle = import_type(&ctx, &ty).expect("imports");
        [
            source(&ctx, handle).to_string(),
            diagnostic.source(handle).to_string(),
        ]
    };
    assert_eq!(shown("storage", vec![]), ["storage", "Never"]);
    assert_eq!(shown("other", vec![]), ["other"; 2]);
    let applied = shown("storage", vec![TyArg::Ty(Ty::int())]);
    assert_eq!(applied, ["storage[Int]"; 2]);
}

/// A node the check has no text for shows as Pliron prints it.
#[test]
fn a_type_outside_the_vocabulary_shows_as_pliron_prints_it() {
    let ctx = context();
    let foreign: TypeHandle = IntegerType::get(&ctx, 7, Signedness::Signless).into();
    assert_eq!(
        source(&ctx, foreign).to_string(),
        foreign.disp(&ctx).to_string()
    );
}

/// Declarations of `Box[mut, //, T, origin]` and of a struct over a pack, with
/// the place 3 bound by `xs`, the binder 0 a struct's `o`, and the binder 1 the
/// origin of a `ref` argument `y`.
struct Declarations;

impl PrinterDeclarations for Declarations {
    fn closure_trait(&self, _: &Context, _: &str) -> Option<TypeHandle> {
        None
    }

    fn infer_only_parameters(&self, symbol: &str) -> Option<Vec<bool>> {
        (symbol == "Box").then(|| vec![true, false, false])
    }

    fn place_name(&self, owner: u32) -> Option<String> {
        (owner == 3).then(|| "xs".to_string())
    }

    fn origin_binder(&self, binder: u32) -> Option<OriginBinderName> {
        match binder {
            0 => Some(OriginBinderName::Declared("o".to_string())),
            1 => Some(OriginBinderName::Argument("y".to_string())),
            _ => None,
        }
    }
}

/// `symbol[True, Bool, origin]`.
fn applied(ctx: &Context, symbol: &str, origin: Origin) -> TypeHandle {
    let arguments = vec![
        TyArg::Val(ParamContext::shared().boolean(true)),
        TyArg::Ty(Ty::bool()),
        TyArg::Origin(origin, OriginKind::Origin),
    ];
    import_type(
        ctx,
        &TyKind::Struct(SymbolRef::new(symbol), arguments).into(),
    )
    .expect("imports")
}

/// A struct whose arguments do not stand one to a parameter keeps them all.
#[test]
fn a_diagnostic_elides_the_infer_only_arguments() {
    let ctx = context();
    let printer = PrinterContext::with_declarations(&ctx, &Declarations);
    let shown = |symbol: &str| {
        let ty = applied(&ctx, symbol, Origin::Static);
        [printer, printer.eliding_infer_only()].map(|printer| printer.source(ty).to_string())
    };
    assert_eq!(shown("Box"), ["Box[true, Bool]", "Box[Bool]"]);
    assert_eq!(shown("Pack"), ["Pack[true, Bool]"; 2]);
}

/// An origin shows by the names in scope. A cast shows as the origin it casts
/// only when that origin has a name, so a nameless one and its cast differ.
#[test]
fn a_diagnostic_names_the_origins_in_scope() {
    let ctx = context();
    let place = |root, path| {
        Origin::Place(OriginPlace {
            root: OwnerId(root),
            path,
        })
    };
    let cast = |origin| Origin::MutCast(Box::new(origin), LitOriginMut::Known(false));
    let binder = |id| Origin::Param(OriginParamId(id));
    let interior = vec![OriginSeg::Interior("element".into())];
    let printer = PrinterContext::with_declarations(&ctx, &Declarations).naming_origins();
    let shown = |origin: Origin| unqualified_type_name(printer, applied(&ctx, "Box", origin));
    assert_eq!(shown(place(3, Vec::new())), "Box[Bool, origin_of(xs)]");
    assert_eq!(shown(place(4, Vec::new())), "Box[Bool, origin_of(#4)]");
    assert_eq!(
        shown(place(3, interior.clone())),
        "Box[Bool, origin_of(xs._get_owned_interior[\"element\"])]"
    );
    assert_eq!(
        shown(Origin::Projected(Box::new(binder(1)), interior)),
        "Box[Bool, origin_of(y)._get_owned_interior[\"element\"]]"
    );
    assert_eq!(shown(binder(0)), "Box[Bool, o]");
    assert_eq!(shown(cast(binder(0))), "Box[Bool, o]");
    assert_eq!(shown(binder(1)), "Box[Bool, origin_of(y)]");
    assert_eq!(shown(binder(2)), "Box[Bool, origin#2]");
    assert_eq!(shown(cast(binder(2))), "Box[Bool, ImmOrigin(origin#2)]");
}
