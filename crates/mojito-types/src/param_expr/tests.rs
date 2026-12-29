use super::*;
use crate::ct::CtLane;
use crate::origin::CallableEnvironment;
use crate::types::TyKind;
use crate::types::{DependentType, FuncTy, TyArg};
use std::collections::hash_map::DefaultHasher;

fn int_param(context: &ParamContext, owner: &str, slot: usize, name: &str) -> ParamExpr {
    context.decl_ref(ParamId::new(owner, slot), name, MetaTy::int())
}

fn literal(context: &ParamContext, value: i64) -> ParamExpr {
    context
        .constant(CtValue::IntLiteral(IntLiteral::from(value)))
        .expect("an integer literal is a constant")
}

fn infix(context: &ParamContext, op: InfixOp, left: &ParamExpr, right: &ParamExpr) -> ParamExpr {
    context
        .infix(op, left, right)
        .expect("well-typed operands build")
}

/// `Bool` parameters `b`, `c`, and `d` of one signature.
fn bool_params(context: &ParamContext) -> [ParamExpr; 3] {
    [(0, "b"), (1, "c"), (2, "d")]
        .map(|(slot, name)| context.decl_ref(ParamId::new("f", slot), name, MetaTy::bool()))
}

fn hash_of(value: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn callable() -> Ty {
    TyKind::Func(Box::new(FuncTy {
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
        returns_reference: false,
        implicit_origins: 0,
        defaults: None,
    }))
    .into()
}

/// The identities the pinned Mojo accepts (`assets/ok/
/// param_expr_normal_form.mojo` and the battery recorded in
/// `docs/notes/param-expr-attributes.md`) are node identity, and the ones it
/// rejects stay distinct.
#[test]
fn param_expr_canonicalization_contract() {
    use InfixOp::{Add, FloorDiv, Mul, Pow, Shl, Sub};

    let context = ParamContext::shared();
    let n = int_param(&context, "f", 0, "n");
    let m = int_param(&context, "f", 1, "m");
    let lit = |value| literal(&context, value);
    let op = |op, left: &ParamExpr, right: &ParamExpr| infix(&context, op, left, right);

    // Reordered, distributed, collected.
    assert_eq!(op(Add, &n, &lit(1)), op(Add, &lit(1), &n));
    assert_eq!(
        op(Mul, &op(Add, &n, &lit(1)), &lit(4)),
        op(Add, &op(Mul, &n, &lit(4)), &lit(4))
    );
    assert_eq!(op(Add, &n, &n), op(Mul, &lit(2), &n));
    // Neutral elements, cancellation, commutativity, associativity.
    assert_eq!(op(Add, &op(Sub, &n, &lit(1)), &lit(1)), n);
    assert_eq!(op(Add, &n, &lit(0)), n);
    assert_eq!(op(Mul, &n, &lit(1)), n);
    assert_eq!(
        op(Sub, &n, &n).as_constant(),
        Some(&CtValue::Int(0)),
        "n - n folds to the machine zero"
    );
    assert_eq!(op(Sub, &op(Mul, &lit(2), &n), &n), n);
    assert_eq!(op(Mul, &n, &m), op(Mul, &m, &n));
    assert_eq!(op(Sub, &op(Add, &n, &m), &m), n);
    assert_eq!(op(Mul, &op(Mul, &n, &n), &n), op(Mul, &n, &op(Mul, &n, &n)));
    assert_eq!(op(Mul, &lit(0), &n).as_constant(), Some(&CtValue::Int(0)));
    assert_eq!(
        op(Mul, &op(Add, &n, &lit(1)), &op(Sub, &n, &lit(1))),
        op(Sub, &op(Mul, &n, &n), &lit(1))
    );
    // A left shift by a constant is a multiplication.
    assert_eq!(op(Shl, &n, &lit(1)), op(Mul, &lit(2), &n));

    // Unary negation, `//`, and `**` are opaque atoms: the pin rejects each
    // of these equalities, so they must stay distinct nodes.
    let neg_n = context.neg(&n).expect("negation builds");
    assert_ne!(op(Add, &neg_n, &n).as_constant(), Some(&CtValue::Int(0)));
    assert_ne!(op(Sub, &lit(0), &n), neg_n);
    assert_ne!(neg_n, op(Mul, &lit(-1), &n));
    assert_ne!(context.neg(&neg_n).expect("negation builds"), n);
    assert_ne!(op(FloorDiv, &n, &lit(1)), n);
    assert_ne!(op(Pow, &n, &lit(2)), op(Mul, &n, &n));
    assert_ne!(op(Add, &n, &lit(1)), op(Add, &n, &lit(2)));

    // Same spelling, unrelated binders.
    let other_n = int_param(&context, "g", 0, "n");
    assert_ne!(n, other_n);
    assert_ne!(op(Add, &n, &lit(1)), op(Add, &other_n, &lit(1)));

    // Canonicalization is idempotent under replacement.
    let expression = op(Mul, &op(Add, &n, &lit(1)), &op(Add, &m, &lit(2)));
    assert_eq!(expression, expression);
    assert_eq!(
        context
            .replace(&expression, &ParamBindings::new())
            .expect("an empty replacement is the identity"),
        expression
    );
}

/// An expression is one node whichever handle of the context builds it, in
/// whichever order, and decoding one gives that node.
#[test]
fn equal_graphs_built_in_different_orders_are_one_node() {
    let build = |reverse: bool| {
        let context = ParamContext::shared();
        let (first, second) = if reverse { ("m", "n") } else { ("n", "m") };
        let a = int_param(&context, "f", usize::from(first == "m"), first);
        let b = int_param(&context, "f", usize::from(second == "m"), second);
        let sum = infix(&context, InfixOp::Add, &a, &b);
        infix(&context, InfixOp::Mul, &sum, &literal(&context, 3))
    };
    let (left, right) = (build(false), build(true));
    assert_eq!(left.0.address(), right.0.address());
    assert_eq!(hash_of(&left), hash_of(&right));
    assert_eq!(left.to_string(), "3 * n + 3 * m");
    let encoded = postcard::to_stdvec(&left).expect("encodes");
    let decoded: ParamExpr = postcard::from_bytes(&encoded).expect("decodes");
    assert_eq!(left.0.address(), decoded.0.address());

    // A same-spelled free binder of another declaration is not merged in.
    let context = ParamContext::shared();
    assert_ne!(
        int_param(&context, "g", 0, "n"),
        int_param(&context, "f", 0, "n")
    );
}

/// Two programs one process compiles may each declare an `f` whose first
/// binder has its own name. Their references are equal, and each shows its
/// own program's.
#[test]
fn a_binder_reference_keeps_the_name_it_was_built_with() {
    let context = ParamContext::shared();
    let of = |name: &str| -> Ty {
        let binder = int_param(&context, "two_programs", 0, name);
        TyKind::Struct(SymbolRef::new("Buf"), vec![TyArg::expr(binder)]).into()
    };
    let (rows, columns) = (of("rows"), of("columns"));
    assert_eq!(rows, columns);
    assert_eq!(hash_of(&rows), hash_of(&columns));
    assert_eq!(rows.to_string(), "Buf[rows]");
    assert_eq!(columns.to_string(), "Buf[columns]");
}

#[test]
fn replacement_folds_and_is_order_independent() {
    let context = ParamContext::shared();
    let n = int_param(&context, "f", 0, "n");
    let m = int_param(&context, "f", 1, "m");
    let expression = infix(
        &context,
        InfixOp::Mul,
        &infix(&context, InfixOp::Add, &n, &literal(&context, 1)),
        &m,
    );
    let bind = |pairs: &[(&ParamExpr, i64)]| {
        let mut bindings = ParamBindings::new();
        for (parameter, value) in pairs {
            let id = parameter.as_decl_ref().expect("a reference").id.clone();
            bindings.bind(id, literal(&context, *value));
        }
        bindings
    };
    let both = context
        .replace(&expression, &bind(&[(&n, 3), (&m, 5)]))
        .expect("replacement");
    assert_eq!(both.as_constant(), Some(&CtValue::Int(20)));
    let staged = context
        .replace(
            &context
                .replace(&expression, &bind(&[(&m, 5)]))
                .expect("replacement"),
            &bind(&[(&n, 3)]),
        )
        .expect("replacement");
    assert_eq!(staged, both);
    // A name entry is the source-lookup adapter and binds by spelling.
    let mut named = ParamBindings::new();
    named.bind_name("n", literal(&context, 3));
    named.bind_name("m", literal(&context, 5));
    assert_eq!(context.replace(&expression, &named).expect("named"), both);
}

#[test]
fn lane_ops_fold_closed_and_stay_nodes_over_a_binder() {
    use crate::ct::CtLane;
    use mojito_ast::ast::Dtype;
    let context = ParamContext::shared();
    let storage = crate::types::kgen_simd_ty(Dtype::Int32, 4);
    let vector = context.type_shape(storage.clone());
    let scalar = context.type_shape(crate::types::kgen_simd_ty(Dtype::UInt8, 1));
    let wrapped = context
        .op(
            ParamOp::Cast,
            &[
                scalar,
                context.constant(CtValue::Int(300)).expect("a constant"),
            ],
        )
        .expect("a closed cast folds");
    assert_eq!(
        wrapped.as_constant(),
        Some(&CtValue::Simd {
            dtype: Dtype::UInt8,
            lanes: vec![CtLane::Int(44)],
        })
    );
    assert_eq!(
        wrapped.meta().as_value(),
        Some(&crate::types::kgen_simd_ty(Dtype::UInt8, 1))
    );
    let n = int_param(&context, "f", 0, "n");
    let int32 = context.type_shape(crate::types::kgen_simd_ty(Dtype::Int32, 1));
    let cast = context
        .op(ParamOp::Cast, &[int32, n.clone()])
        .expect("a cast node");
    let splat = context
        .op(ParamOp::SimdSplat, &[vector, cast])
        .expect("a splat node");
    assert!(matches!(
        splat.kind(),
        ParamKind::Op {
            op: ParamOp::SimdSplat,
            ..
        }
    ));
    assert_eq!(splat.meta().as_value(), Some(&storage));
    let mut bindings = ParamBindings::new();
    bindings.bind(
        n.as_decl_ref().expect("a reference").id.clone(),
        literal(&context, -1),
    );
    assert_eq!(
        context
            .replace(&splat, &bindings)
            .expect("the binding folds")
            .as_constant(),
        Some(&CtValue::Simd {
            dtype: Dtype::Int32,
            lanes: vec![CtLane::Int(-1); 4],
        })
    );
}

#[test]
fn literal_and_machine_arguments_agree_after_contextual_conversion() {
    let context = ParamContext::shared();
    let from_literal = context
        .constant_as(CtValue::IntLiteral(IntLiteral::from(3_i64)), &Ty::int())
        .expect("a literal converts to Int");
    let from_machine = context.constant(CtValue::Int(3)).expect("a constant");
    assert_eq!(from_literal, from_machine);
    // Exact literal arithmetic is not narrowed.
    let big = context
        .constant(CtValue::IntLiteral(IntLiteral::from(i64::MAX)))
        .expect("a constant");
    let exact = infix(&context, InfixOp::Add, &big, &literal(&context, 1));
    assert_eq!(
        exact.as_constant(),
        Some(&CtValue::IntLiteral(
            IntLiteral::from(i64::MAX).add(&IntLiteral::from(1_i64))
        ))
    );
    // Machine arithmetic wraps, and a literal beside it converts first.
    let machine_max = context
        .constant(CtValue::Int(i64::MAX))
        .expect("a constant");
    let wrapped = infix(&context, InfixOp::Add, &machine_max, &literal(&context, 1));
    assert_eq!(wrapped.as_constant(), Some(&CtValue::Int(i64::MIN)));
}

#[test]
fn a_literal_compared_with_a_simd_parameter_materializes_at_its_type() {
    let context = ParamContext::shared();
    let uint8 = crate::types::canonical_simd_ty(Dtype::UInt8, 1);
    let x = context.decl_ref(ParamId::new("g", 0), "x", MetaTy::value(uint8.clone()));
    let below = infix(&context, InfixOp::Lt, &x, &literal(&context, 10));
    assert_eq!(*below.meta(), MetaTy::bool());
    let at_ten = context
        .constant_as(CtValue::IntLiteral(IntLiteral::from(10_i64)), &uint8)
        .expect("a literal converts to UInt8");
    let bound = context
        .op(ParamOp::Lt, &[x.clone(), at_ten])
        .expect("two UInt8 operands compare");
    assert_eq!(below, bound);
    // A vector's literal splats across its lanes.
    let lanes = context.decl_ref(
        ParamId::new("g", 1),
        "v",
        MetaTy::value(crate::types::canonical_simd_ty(Dtype::Int32, 4)),
    );
    let equal = infix(&context, InfixOp::Eq, &literal(&context, 3), &lanes);
    assert_eq!(*equal.meta(), MetaTy::bool());
    // A float literal has no `UInt8` conversion, as the pin's
    // `SIMD.__init__(FloatLiteral)` requires a floating-point dtype.
    let half = context
        .constant(CtValue::FloatLiteral(
            mojito_common::literal::FloatLiteral::from_f64(1.5).expect("finite"),
        ))
        .expect("a constant");
    assert!(matches!(
        context.infix(InfixOp::Lt, &x, &half),
        Err(ParamError::TypeMismatch { .. })
    ));
}

/// A literal beside a `Scalar` of open dtype is upstream's
/// `SIMD.__init__(IntLiteral)` struct value over its literal convert at the
/// symbolic storage, which folds to the scalar once the dtype closes.
#[test]
fn a_literal_compared_at_an_open_simd_type_folds_once_the_dtype_closes() {
    let context = ParamContext::shared();
    let dt = context.decl_ref(ParamId::new("g", 0), "dt", MetaTy::value(Ty::dtype()));
    let open = Ty::simd(
        crate::types::SimdDtype::Expr(dt),
        crate::types::SimdWidth::Known(1),
    );
    let x = context.decl_ref(ParamId::new("g", 1), "x", MetaTy::value(open));
    let differs = infix(&context, InfixOp::Eq, &x, &literal(&context, 3));
    assert_eq!(*differs.meta(), MetaTy::bool());
    let int32 = crate::types::canonical_simd_ty(Dtype::Int32, 1);
    let at = |value: i64| {
        context
            .constant_as(CtValue::IntLiteral(IntLiteral::from(value)), &int32)
            .expect("a literal converts to Int32")
    };
    let decided = |value: i64| {
        let mut bindings = ParamBindings::new();
        bindings.bind_name(
            "dt",
            context
                .constant(crate::types::dtype_value(Dtype::Int32))
                .expect("a dtype is a constant"),
        );
        bindings.bind_name("x", at(value));
        context
            .replace(&differs, &bindings)
            .expect("replacement")
            .as_bool()
    };
    assert_eq!(decided(3), Some(true));
    assert_eq!(decided(4), Some(false));
}

#[test]
fn signature_slots_are_alpha_equivalent_and_capture_avoiding() {
    let context = ParamContext::shared();
    let slot = context.index_ref(0, 0, MetaTy::int());
    let outer = context.index_ref(1, 0, MetaTy::int());
    let body = infix(&context, InfixOp::Add, &slot, &outer);

    // Binding the outer frame from depth 1 leaves the inner slot alone and
    // shifts the replacement's own free slots past the binder it crossed.
    let mut bindings = ParamBindings::new();
    bindings.push_frame(vec![Some(context.index_ref(0, 7, MetaTy::int()))]);
    let replaced = context
        .replace_at(&body, &bindings, 1, &mut HashMap::new())
        .expect("replacement");
    let expected = infix(
        &context,
        InfixOp::Add,
        &slot,
        &context.index_ref(1, 7, MetaTy::int()),
    );
    assert_eq!(replaced, expected);
}

#[test]
fn constants_keep_bits_order_and_field_identity() {
    let context = ParamContext::shared();
    let zero = context
        .constant(CtValue::Float(0.0_f64.to_bits()))
        .expect("constant");
    let negative_zero = context
        .constant(CtValue::Float((-0.0_f64).to_bits()))
        .expect("constant");
    assert_ne!(zero, negative_zero, "float identity is by bits");
    let tuple = |values: Vec<CtValue>| context.constant(CtValue::Tuple(values)).expect("constant");
    assert_ne!(
        tuple(vec![CtValue::Int(1), CtValue::Int(2)]),
        tuple(vec![CtValue::Int(2), CtValue::Int(1)])
    );
    let point = |x, y| CtValue::Struct {
        name: SymbolRef::new("Point"),
        fields: vec![
            ("x".to_string(), CtValue::Int(x)),
            ("y".to_string(), CtValue::Int(y)),
        ],
    };
    assert_ne!(
        context.constant(point(1, 2)).expect("constant"),
        context.constant(point(2, 1)).expect("constant")
    );
    assert_eq!(
        context.constant(point(1, 2)).expect("constant").meta(),
        &MetaTy::value(TyKind::Struct(SymbolRef::new("Point"), Vec::new()).into())
    );
}

/// Two constructions storing the same fields are one parameter and two
/// nodes, so the context keeps what each one shows,
/// above it in an expression and inside a type too.
#[test]
fn a_context_keeps_each_spelling_of_a_struct_value() {
    let context = ParamContext::shared();
    let n = int_param(&context, "f", 0, "n");
    let zero = context.constant(CtValue::Int(0)).expect("a constant");
    let point: Ty = TyKind::Struct(SymbolRef::new("L"), Vec::new()).into();
    let build = |symbol: &str, args: &[ParamExpr]| {
        let spelling = context.apply(symbol, args, MetaTy::value(point.clone()));
        context.struct_value(&[("v".to_string(), n.clone())], &spelling)
    };
    let short = || build("L.__init__", std::slice::from_ref(&n));
    let long = || build("L.__init__$2", &[n.clone(), zero.clone()]);
    let of = |value: ParamExpr| -> Ty {
        TyKind::Struct(SymbolRef::new("Tagged"), vec![TyArg::expr(value)]).into()
    };

    assert_eq!(short(), long());
    assert_eq!(hash_of(&short()), hash_of(&long()));
    assert_eq!(short().to_string(), "L(n)");
    assert_eq!(long().to_string(), "L(n, 0)");
    let ord =
        |value: &ParamExpr| context.apply("L.ord", std::slice::from_ref(value), MetaTy::int());
    assert_eq!(ord(&short()), ord(&long()));
    assert_ne!(ord(&short()).to_string(), ord(&long()).to_string());

    let [short_ty, long_ty] = [short(), long()].map(of);
    assert_eq!(short_ty, long_ty);
    assert_ne!(short_ty.to_string(), long_ty.to_string());
    assert!(short_ty.ptr_eq(&of(short())));
    assert!(long_ty.ptr_eq(&of(long())));
    assert!(!short_ty.ptr_eq(&long_ty));
}

#[test]
fn invalid_nodes_are_rejected() {
    let context = ParamContext::shared();
    let n = int_param(&context, "f", 0, "n");
    let flag = context.decl_ref(ParamId::new("f", 1), "flag", MetaTy::bool());
    assert!(matches!(
        context.infix(InfixOp::Add, &n, &flag),
        Err(ParamError::TypeMismatch { .. })
    ));
    assert!(matches!(
        context.op(ParamOp::Cond, &[flag.clone(), n.clone()]),
        Err(ParamError::Arity { .. })
    ));
    assert!(matches!(
        context.op(ParamOp::BoolAnd, &[flag, n.clone()]),
        Err(ParamError::TypeMismatch { .. })
    ));
    assert!(matches!(
        context.conforms(&n, "Copyable"),
        Err(ParamError::TypeMismatch { .. })
    ));
    assert!(matches!(
        context.constant(CtValue::FuncSymbol(crate::ct::FuncSymbolRef {
            symbol: SymbolRef::new("twice"),
            arguments: vec![TyArg::expr(n)],
        })),
        Err(ParamError::NotConstant(_))
    ));
}

#[test]
fn partial_operators_stay_unevaluated_until_required() {
    let context = ParamContext::shared();
    let divided = infix(
        &context,
        InfixOp::FloorDiv,
        &literal(&context, 1),
        &literal(&context, 0),
    );
    assert!(divided.as_constant().is_none());
    assert!(divided.is_closed());
    assert_eq!(
        divided.require_constant(),
        Err(ParamError::Arithmetic(
            "invalid exact compile-time arithmetic".to_string()
        ))
    );
    // An `Int` zero divisor is total: `__floordiv__` masks it to `0`.
    let one = context.constant(CtValue::Int(1)).expect("constant");
    let zero = context.constant(CtValue::Int(0)).expect("constant");
    assert_eq!(
        infix(&context, InfixOp::FloorDiv, &one, &zero).require_constant(),
        Ok(CtValue::Int(0))
    );
    assert_eq!(
        infix(&context, InfixOp::Mod, &one, &zero).require_constant(),
        Ok(CtValue::Int(0))
    );
    // A cancellation does not erase the partial atom's error.
    let canceled = infix(&context, InfixOp::Sub, &divided, &divided);
    assert!(canceled.as_constant().is_none());
}

/// `rebuild` keeps what replacement and cancellation kept, where `op` folds
/// or cancels it, and is `op` on every other canonical node.
#[test]
fn rebuild_keeps_unfolded_atoms_and_canceled_partial_terms() {
    let context = ParamContext::shared();
    let rebuilt = |expr: &ParamExpr| match expr.kind() {
        ParamKind::Op { op, operands } => context.rebuild(*op, operands).expect("rebuilds"),
        _ => expr.clone(),
    };
    let n = int_param(&context, "f", 0, "n");
    let halved = infix(&context, InfixOp::FloorDiv, &n, &literal(&context, 2));
    let mut bindings = ParamBindings::new();
    bindings.bind_name("n", literal(&context, 8));
    let atom = context.replace(&halved, &bindings).expect("replacement");
    assert_eq!(atom.to_string(), "8 // 2");
    assert_eq!(rebuilt(&atom), atom);
    let closed = [literal(&context, 8), literal(&context, 2)];
    assert_eq!(
        context
            .op(ParamOp::FloorDiv, &closed)
            .expect("folds")
            .as_constant(),
        Some(&CtValue::IntLiteral(IntLiteral::from(4_i64)))
    );

    let one = context.constant(CtValue::Int(1)).expect("constant");
    let zero = context.constant(CtValue::Int(0)).expect("constant");
    let negative = context.constant(CtValue::Int(-1)).expect("constant");
    let invalid = infix(&context, InfixOp::Shl, &one, &negative);
    let m = int_param(&context, "f", 1, "m");
    let product = infix(&context, InfixOp::Mul, &m, &invalid);
    let canceled = infix(&context, InfixOp::Sub, &product, &product);
    let shifted = context
        .rebuild(ParamOp::Add, &[canceled.clone(), n.clone()])
        .expect("rebuilds");
    for kept in [&canceled, &shifted] {
        assert!(!kept.is_total(), "{kept}");
        assert_eq!(&rebuilt(kept), kept);
    }
    for canonical in [&halved, &product, &infix(&context, InfixOp::Mul, &n, &m)] {
        assert_eq!(&rebuilt(canonical), canonical);
    }
    // A shape no constructor keeps is canonicalized as `op` would.
    let total = context.rebuild(ParamOp::Mul, &[zero, n]);
    assert_eq!(
        total.expect("rebuilds").as_constant(),
        Some(&CtValue::Int(0))
    );
}

#[test]
fn propositions_are_three_valued() {
    let context = ParamContext::shared();
    let n = int_param(&context, "f", 0, "n");
    let m = int_param(&context, "f", 1, "m");
    let increment = infix(&context, InfixOp::Add, &n, &literal(&context, 1));
    let equal = infix(&context, InfixOp::Eq, &increment, &m);
    assert!(matches!(
        ConstraintVerdict::from(equal.clone()),
        ConstraintVerdict::Residual(_)
    ));
    // Negating a residual is a residual, never a proof.
    let negated = context.not(&equal).expect("negation builds");
    assert!(matches!(
        ConstraintVerdict::from(negated.clone()),
        ConstraintVerdict::Residual(_)
    ));
    assert_eq!(context.not(&negated).expect("negation builds"), equal);
    // Canonical identity proves, a constant difference refutes.
    let reordered = infix(&context, InfixOp::Add, &literal(&context, 1), &n);
    assert!(
        ConstraintVerdict::from(infix(&context, InfixOp::Eq, &increment, &reordered)).is_proven()
    );
    let plus_two = infix(&context, InfixOp::Add, &n, &literal(&context, 2));
    assert!(
        ConstraintVerdict::from(infix(&context, InfixOp::Eq, &increment, &plus_two)).is_disproven()
    );

    let constraint = ParamConstraint {
        proposition: equal,
        message: Some("increment required".to_string()),
        location: None,
    };
    let bound = |n_value, m_value| {
        let mut bindings = ParamBindings::new();
        bindings.bind_name("n", literal(&context, n_value));
        bindings.bind_name("m", literal(&context, m_value));
        constraint.verdict(&context, &bindings).expect("verdict")
    };
    assert!(bound(3, 4).is_proven());
    assert!(bound(3, 5).is_disproven());
    // False dominates `and`; a residual beside True stays residual.
    let falsum = context.boolean(false);
    let conjunction = context
        .op(ParamOp::BoolAnd, &[constraint.proposition.clone(), falsum])
        .expect("conjunction");
    assert_eq!(conjunction.as_bool(), Some(false));
}

#[test]
fn expansion_is_budgeted() {
    let context = ParamContext::shared();
    // (a0 + ... + a69) squared has 2_485 monomials; cubed exceeds the budget.
    let mut sum = int_param(&context, "f", 0, "a0");
    for slot in 1..70 {
        let next = int_param(&context, "f", slot, &format!("a{slot}"));
        sum = infix(&context, InfixOp::Add, &sum, &next);
    }
    let squared = infix(&context, InfixOp::Mul, &sum, &sum);
    assert!(matches!(
        context.infix(InfixOp::Mul, &squared, &sum),
        Err(ParamError::Budget {
            limit: MAX_MONOMIALS
        })
    ));
}

#[test]
fn finite_selection_folds_to_its_type() {
    let context = ParamContext::shared();
    let index = int_param(&context, "f", 0, "i");
    let selection = context
        .select(vec![Ty::int(), Ty::bool()], &index)
        .expect("selection builds");
    let dependent = DependentType::resolve(selection);
    assert!(matches!(dependent.kind(), TyKind::Dependent(_)));
    let mut bindings = ParamBindings::new();
    bindings.bind_name("i", literal(&context, 1));
    let resolved =
        crate::types::replace_parameters(&context, &dependent, &bindings, 0).expect("replacement");
    assert!(resolved.is_bool());
    // Holes never prove each other equal.
    assert_ne!(
        context.hole(HoleKind::Unknown, MetaTy::int()),
        context.hole(HoleKind::Unknown, MetaTy::int())
    );
}

/// A selection typed by a trait (`#kgen.param_list.get<…> : +AnyType`)
/// keeps that type through the constant-index fold, the homogeneous fold,
/// the residual node, and the replacement of a residual read whose list
/// binds to a constant; `DependentType::resolve` still gives the folded
/// type itself.
#[test]
fn a_trait_typed_selection_keeps_its_trait_through_every_fold() {
    let context = ParamContext::shared();
    let any_type = MetaTy::Trait(TyKind::Trait(vec!["AnyType".to_string()]).into());
    assert!(any_type.is_type() && any_type.is_canonical());
    assert!(!MetaTy::int().is_type());
    assert_eq!(any_type.erased(), MetaTy::Type);
    assert_eq!(any_type.to_string(), "AnyType");
    assert_eq!(any_type.type_traits(), Some(&["AnyType".to_string()][..]));
    let index = int_param(&context, "f", 0, "i");
    let one = context.constant(CtValue::Int(1)).expect("constant");

    let constant = context
        .select_as(vec![Ty::bool(), Ty::int()], &one, &any_type)
        .expect("selection builds");
    assert_eq!(constant.meta(), &any_type);
    assert!(DependentType::resolve(constant).is_int());

    let homogeneous = context
        .select_as(vec![Ty::int(), Ty::int()], &index, &any_type)
        .expect("selection builds");
    assert_eq!(homogeneous.meta(), &any_type);
    assert!(DependentType::resolve(homogeneous).is_int());

    let residual = context
        .select_as(vec![Ty::bool(), Ty::int()], &index, &any_type)
        .expect("selection builds");
    assert_eq!(residual.meta(), &any_type);
    assert_ne!(
        residual,
        context
            .select(vec![Ty::bool(), Ty::int()], &index)
            .expect("selection builds"),
        "the trait is part of the selection's type"
    );

    let list = context.decl_ref(ParamId::new("f", 1), "L", MetaTy::type_list());
    let read = context
        .list_get_as(&list, &index, Some(&any_type))
        .expect("read builds");
    assert_eq!(read.meta(), &any_type);
    let mut bindings = ParamBindings::new();
    bindings.bind(
        ParamId::new("f", 1),
        context.type_list(vec![Ty::bool(), Ty::int()]),
    );
    let replaced = context.replace(&read, &bindings).expect("replacement");
    assert!(
        matches!(replaced.kind(), ParamKind::Select { .. }),
        "{replaced}"
    );
    assert_eq!(replaced.meta(), &any_type);
}

/// Type identity replaces; a required value evaluates. The pinned Mojo keeps
/// `n // 2` at `n = 8` unfolded (`Buf[8 // 2]` is not `Buf[4]`), while a
/// default over the same expression has the value `4`.
#[test]
fn replacement_keeps_opaque_atoms_unfolded_and_evaluation_folds_them() {
    let context = ParamContext::shared();
    let n = int_param(&context, "f", 0, "n");
    let halved = infix(&context, InfixOp::FloorDiv, &n, &literal(&context, 2));
    let shifted = infix(&context, InfixOp::Add, &halved, &literal(&context, 1));
    let mut bindings = ParamBindings::new();
    bindings.bind_name("n", literal(&context, 8));

    let replaced = context.replace(&shifted, &bindings).expect("replacement");
    assert!(replaced.as_constant().is_none(), "{replaced}");
    assert_eq!(replaced.to_string(), "8 // 2 + 1");
    assert_eq!(
        context.evaluate(&shifted, &bindings),
        Ok(ParamEval::Constant(CtValue::Int(5)))
    );
    // A literal expression has no parameter to substitute and folds when it
    // is built, as `Buf[8 // 2]` spelled in source does.
    let eight = context.constant(CtValue::Int(8)).expect("constant");
    assert_eq!(
        infix(&context, InfixOp::FloorDiv, &eight, &literal(&context, 2)).as_constant(),
        Some(&CtValue::Int(4))
    );
    // The polynomial part does re-fold under replacement.
    let successor = infix(&context, InfixOp::Add, &n, &literal(&context, 1));
    assert_eq!(
        context
            .replace(&successor, &bindings)
            .expect("replacement")
            .as_constant(),
        Some(&CtValue::Int(9))
    );
    // A negation folds over a constant operand, as the pin's `-n` at
    // `n = 8` is `-8`.
    let negated = context.neg(&n).expect("negation");
    assert_eq!(
        context
            .replace(&negated, &bindings)
            .expect("replacement")
            .as_constant(),
        Some(&CtValue::Int(-8))
    );
    // `/` is the builtin `pop.div`, which the pin simplifies under
    // replacement: `W[n / 2]` at `n = 7` is `W[3]`.
    let mut seven = ParamBindings::new();
    seven.bind_name("n", literal(&context, 7));
    let quotient = infix(&context, InfixOp::Div, &n, &literal(&context, 2));
    assert_eq!(
        context
            .replace(&quotient, &seven)
            .expect("replacement")
            .as_constant(),
        Some(&CtValue::Int(3))
    );
}

/// `/` over machine integers is `pop.div`: it truncates toward zero, wraps
/// `MIN / -1`, and cannot simplify a zero divisor. Only an `IntLiteral`
/// pair divides exactly, into a `FloatLiteral`.
#[test]
fn true_division_truncates_machine_integers() {
    let div = |left: CtValue, right: CtValue| fold::fold_infix(InfixOp::Div, &left, &right);
    let lit = |value: i64| CtValue::IntLiteral(IntLiteral::from(value));
    assert_eq!(div(CtValue::Int(-7), lit(2)), Ok(CtValue::Int(-3)));
    assert_eq!(div(lit(7), CtValue::Int(-2)), Ok(CtValue::Int(-3)));
    assert_eq!(
        div(CtValue::Int(i64::MIN), CtValue::Int(-1)),
        Ok(CtValue::Int(i64::MIN))
    );
    assert_eq!(
        div(CtValue::UInt(7), CtValue::UInt(2)),
        Ok(CtValue::UInt(3))
    );
    assert_eq!(
        div(CtValue::Int(7), CtValue::Int(0)),
        Err(ParamError::Arithmetic(
            "could not simplify operator div(7, 0)".to_string()
        ))
    );
    let half = mojito_common::literal::FloatLiteral::from_int(&IntLiteral::from(7_i64))
        .div(&mojito_common::literal::FloatLiteral::from_int(
            &IntLiteral::from(2_i64),
        ))
        .map(CtValue::FloatLiteral);
    assert_eq!(div(lit(7), lit(2)).ok(), half);
    let lanes = |values: [i128; 2]| CtValue::Simd {
        dtype: mojito_ast::ast::Dtype::Int32,
        lanes: values.map(CtLane::Int).to_vec(),
    };
    assert_eq!(div(lanes([7, -7]), lanes([2, 2])), Ok(lanes([3, -3])));
    assert!(div(lanes([7, -7]), lanes([2, 0])).is_err());
}

/// `param_list.get` over a pack that is still a parameter is a residual
/// dependent type; binding the pack gives the finite selection, and binding
/// the index too gives the element.
#[test]
fn pack_element_resolves_as_its_pack_and_index_bind() {
    let context = ParamContext::shared();
    let pack = context.decl_ref(ParamId::new("S", 0), "Ts", MetaTy::type_list());
    let index = int_param(&context, "S.get", 0, "i");
    let element = context.list_get(&pack, &index).expect("element builds");
    assert_eq!(element.meta(), &MetaTy::Type);
    assert_eq!(element.to_string(), "Ts[i]");
    let dependent = DependentType::resolve(element.clone());
    let TyKind::Dependent(wrapper) = dependent.kind() else {
        panic!("an unbound pack element stays dependent: {dependent}");
    };
    assert!(wrapper.pack_element().is_some());
    assert_eq!(element, context.list_get(&pack, &index).expect("rebuilds"));

    let types = CtValue::Tuple(vec![CtValue::Type(Ty::int()), CtValue::Type(Ty::bool())]);
    let mut pack_only = ParamBindings::new();
    pack_only.bind_name("Ts", context.constant(types).expect("constant"));
    let selected = context.replace(&element, &pack_only).expect("replacement");
    assert!(
        matches!(selected.kind(), ParamKind::Select { .. }),
        "{selected}"
    );

    let mut both = pack_only.clone();
    both.bind_name("i", literal(&context, 1));
    assert_eq!(
        crate::types::replace_parameters(&context, &dependent, &both, 0),
        Ok(Ty::bool())
    );

    // One pack forwarded as another keeps the residual element.
    let outer = context.decl_ref(ParamId::new("Outer", 0), "Us", MetaTy::type_list());
    let mut forwarded = ParamBindings::new();
    forwarded.bind_name("Ts", outer);
    let renamed = context.replace(&element, &forwarded).expect("replacement");
    assert_eq!(renamed.to_string(), "Us[i]");

    let mut out_of_range = pack_only;
    out_of_range.bind_name("i", literal(&context, 2));
    assert!(context.replace(&element, &out_of_range).is_err());
    assert!(context.list_get(&index, &index).is_err());
    assert!(context.list_get(&pack, &literal(&context, -1)).is_err());
}

/// `variadic_ptrremove_map` over `variadic_ptr_map` of a pack still open
/// is the pack itself, and binding the pack maps it element-wise, each
/// pointer in the map's address space.
#[test]
fn pointer_map_and_remove_undo_each_other() {
    let context = ParamContext::shared();
    let pack = context.decl_ref(ParamId::new("S", 0), "Ts", MetaTy::type_list());
    let space = crate::types::AddressSpaceSlot::Known(1);
    let pointers = context
        .list_pointer_map(&pack, space.clone())
        .expect("a pack maps");
    assert!(
        matches!(pointers.kind(), ParamKind::ListTabulate { .. }),
        "{pointers}"
    );
    assert_eq!(context.list_pointer_remove(&pointers), Ok(pack));

    let types = CtValue::Tuple(vec![CtValue::Type(Ty::int()), CtValue::Type(Ty::bool())]);
    let mut bound = ParamBindings::new();
    bound.bind_name("Ts", context.constant(types.clone()).expect("constant"));
    let closed = context.replace(&pointers, &bound).expect("replacement");
    let pointer = |ty: Ty| CtValue::Type(Ty::kgen_pointer(ty, space.clone()));
    assert_eq!(
        closed.as_constant(),
        Some(&CtValue::Tuple(vec![
            pointer(Ty::int()),
            pointer(Ty::bool())
        ]))
    );
    assert_eq!(
        context
            .list_pointer_remove(&closed)
            .expect("pointers remove")
            .as_constant(),
        Some(&types)
    );

    let plain = context.constant(types).expect("constant");
    assert!(context.list_pointer_remove(&plain).is_err());
}

/// A `SIMDLength` index reads as its lane count: a closed length selects
/// its element, and a length still a parameter gives the element at its
/// lane count, as upstream's `__getitem_param__[idx: SIMDLength]` reads
/// `idx._mlir_value`.
#[test]
fn simd_length_index_reads_as_its_lane_count() {
    let context = ParamContext::shared();
    let types = context
        .constant(CtValue::Tuple(vec![
            CtValue::Type(Ty::int()),
            CtValue::Type(Ty::bool()),
        ]))
        .expect("constant");
    let one = context
        .constant(crate::types::simd_length_value(1))
        .expect("length");
    let element = context.list_get(&types, &one).expect("element builds");
    assert_eq!(DependentType::resolve(element), Ty::bool());

    let pack = context.decl_ref(ParamId::new("S", 0), "Ts", MetaTy::type_list());
    let length = context.decl_ref(
        ParamId::new("S.get", 0),
        "idx",
        MetaTy::value(crate::types::simd_length_ty()),
    );
    let element = context.list_get(&pack, &length).expect("element builds");
    let image = crate::types::simd_length_image(&context, &length).expect("image");
    assert_eq!(
        element,
        context.list_get(&pack, &image).expect("element builds")
    );
}

/// An application is a node by structure, never a constant, and prints as
/// Mojo spells it: `f(3)`.
#[test]
fn param_apply_is_structural_and_unfolded() {
    let context = ParamContext::shared();
    let seven = literal(&context, 7);
    let applied = context.apply("f", std::slice::from_ref(&seven), MetaTy::int());
    assert_eq!(
        applied,
        context.apply("f", std::slice::from_ref(&seven), MetaTy::int())
    );
    assert_ne!(
        applied,
        context.apply("g", std::slice::from_ref(&seven), MetaTy::int())
    );
    assert_ne!(
        applied,
        context.apply("f", &[literal(&context, 8)], MetaTy::int())
    );
    assert_eq!(
        hash_of(&applied),
        hash_of(&context.apply("f", &[seven], MetaTy::int()))
    );
    assert!(applied.is_closed());
    assert!(applied.as_constant().is_none());
    assert!(matches!(
        applied.require_constant(),
        Err(ParamError::NotConstant(_))
    ));
    assert_eq!(applied.to_string(), "f(7)");
    // The chain `C = B * 2` over `B = f(3)` is one canonical node on both
    // sides of a signature, and never the folded `8`.
    let b = context.apply("f", &[literal(&context, 3)], MetaTy::int());
    let c = infix(&context, InfixOp::Mul, &b, &literal(&context, 2));
    assert_eq!(c, infix(&context, InfixOp::Mul, &literal(&context, 2), &b));
    assert_ne!(c, literal(&context, 8));
    assert_eq!(context.fold(&c).expect("fold rebuilds"), c);
    // Replacement reaches the arguments; a bound argument stays applied.
    let n = int_param(&context, "g", 0, "n");
    let over_n = context.apply("f", &[n], MetaTy::int());
    let three = context.constant(CtValue::Int(3)).expect("constant");
    let mut bindings = ParamBindings::new();
    bindings.bind_name("n", three.clone());
    assert_eq!(
        context.replace(&over_n, &bindings).expect("replacement"),
        context.apply("f", &[three], MetaTy::int())
    );
    // Replacement reaches the declared result too: `S[n](n)` at `n = 3` is
    // an `S[3]`.
    let n = int_param(&context, "g", 0, "n");
    let over =
        |argument: TyArg| MetaTy::value(TyKind::Struct(SymbolRef::new("S"), vec![argument]).into());
    let construction = context.apply(
        "S.__init__",
        std::slice::from_ref(&n),
        over(TyArg::expr(n.clone())),
    );
    assert_eq!(
        *context
            .replace(&construction, &bindings)
            .expect("replacement")
            .meta(),
        over(TyArg::value(CtValue::Int(3)))
    );
    // KGEN's layout read is an `index` application over a type and a
    // target, which only the elaborator answers.
    let query = context.layout_query(
        LayoutQuery::Align,
        &context.type_shape(Ty::int()),
        &context.current_target(),
    );
    assert!(matches!(
        query.kind(),
        ParamKind::Apply { function, args } if function == GET_ALIGNOF_FUNCTION && args.len() == 2
    ));
    assert_eq!(*query.meta(), MetaTy::value(TyKind::Index.into()));
}

/// A builtin construction's struct value is identified by its fields: two
/// spellings over equal fields are one value, a field read is the field,
/// replacement reaches the fields, and an answered construction is the
/// value it computes.
#[test]
fn struct_value_identity_is_its_fields() {
    let context = ParamContext::shared();
    let point = MetaTy::value(TyKind::Struct(SymbolRef::new("L"), Vec::new()).into());
    let n = int_param(&context, "f", 0, "n");
    let zero = context.constant(CtValue::Int(0)).expect("constant");
    let one_arg = context.apply("L.__init__", std::slice::from_ref(&n), point.clone());
    let two_args = context.apply("L.__init__$2", &[n.clone(), zero], point);
    let fields = [("v".to_string(), n.clone())];
    let value = context.struct_value(&fields, &one_arg);
    let respelled = context.struct_value(&fields, &two_args);
    assert_eq!(value, respelled);
    assert_eq!(hash_of(&value), hash_of(&respelled));
    assert_eq!(value.to_string(), "L(n)");
    assert_eq!(respelled.to_string(), "L(n, 0)");
    assert_eq!(
        context
            .field(&value, "v", MetaTy::int())
            .expect("a stored field"),
        n
    );
    let two = context.constant(CtValue::Int(2)).expect("constant");
    let mut bindings = ParamBindings::new();
    bindings.bind_name("n", two.clone());
    let replaced = context.replace(&value, &bindings).expect("replacement");
    assert!(
        matches!(replaced.kind(), ParamKind::StructValue { fields, .. }
        if fields == &[("v".to_string(), two)])
    );
    let frozen = CtValue::Struct {
        name: SymbolRef::new("L"),
        fields: vec![("v".to_string(), CtValue::Int(2))],
    };
    let answered = context
        .answer_applications(&replaced, &mut |_, _| Ok(Some(frozen.clone())))
        .expect("answers");
    assert_eq!(answered.as_constant(), Some(&frozen));
}

/// A construction from a value's own fields is that value, as the pin
/// shows `SIMDLength(mlir_value=m._mlir_value)` as `m`; fields of another
/// value, or a construction of another type, are not.
#[test]
fn struct_value_of_own_fields_is_the_value() {
    let context = ParamContext::shared();
    let length = MetaTy::value(TyKind::Struct(SymbolRef::new("L"), Vec::new()).into());
    let other = MetaTy::value(TyKind::Struct(SymbolRef::new("K"), Vec::new()).into());
    let m = context.decl_ref(ParamId::new("f", 0), "m", length.clone());
    let k = context.decl_ref(ParamId::new("f", 1), "k", length.clone());
    let read = |base: &ParamExpr| {
        context
            .field(base, "v", MetaTy::int())
            .expect("a field read")
    };
    let spelled = |meta: &MetaTy, field: &ParamExpr| {
        let spelling = context.apply("L.__init__", std::slice::from_ref(field), meta.clone());
        context.struct_value(&[("v".to_string(), field.clone())], &spelling)
    };
    let constructed = |value: &ParamExpr| matches!(value.kind(), ParamKind::StructValue { .. });
    assert_eq!(spelled(&length, &read(&m)), m);
    assert!(constructed(&spelled(&other, &read(&m))));
    let mixed = context.struct_value(
        &[("v".to_string(), read(&m)), ("w".to_string(), read(&k))],
        &context.apply("L.__init__", &[read(&m), read(&k)], length.clone()),
    );
    assert!(constructed(&mixed));
    let misnamed = context.struct_value(
        &[("w".to_string(), read(&m))],
        &context.apply("L.__init__", &[read(&m)], length),
    );
    assert!(constructed(&misnamed));
}

/// A construction whose field is a closed construction freezes to the
/// nested struct constant (`AddressSpace(SIMDLength(3))`), as upstream's
/// nested `#lit.struct` attribute; one whose nested field reads a
/// parameter does not.
#[test]
fn nested_closed_construction_freezes() {
    let context = ParamContext::shared();
    let inner_ty = MetaTy::value(TyKind::Struct(SymbolRef::new("L"), Vec::new()).into());
    let outer_ty = MetaTy::value(TyKind::Struct(SymbolRef::new("K"), Vec::new()).into());
    let construct = |meta: &MetaTy, init: &str, field: &str, value: &ParamExpr| {
        let spelling = context.apply(init, std::slice::from_ref(value), meta.clone());
        context.struct_value(&[(field.to_string(), value.clone())], &spelling)
    };
    let three = context.constant(CtValue::Index(3)).expect("constant");
    let inner = construct(&inner_ty, "L.__init__", "v", &three);
    let outer = construct(&outer_ty, "K.__init__", "w", &inner);
    assert_eq!(
        outer.frozen_struct(),
        Some(CtValue::Struct {
            name: SymbolRef::new("K"),
            fields: vec![(
                "w".to_string(),
                CtValue::Struct {
                    name: SymbolRef::new("L"),
                    fields: vec![("v".to_string(), CtValue::Index(3))],
                },
            )],
        })
    );
    let n = int_param(&context, "f", 0, "n");
    let open = construct(
        &outer_ty,
        "K.__init__",
        "w",
        &construct(&inner_ty, "L.__init__", "v", &n),
    );
    assert_eq!(open.frozen_struct(), None);
}

/// An operator method's application displays as its operator, as the pin
/// shows a folded struct operator: forward, reflected, and unary.
#[test]
fn dunder_application_displays_as_its_operator() {
    let context = ParamContext::shared();
    let point = MetaTy::value(TyKind::Struct(SymbolRef::new("L"), Vec::new()).into());
    let n = int_param(&context, "f", 0, "n");
    let left = context.apply("L.__init__", std::slice::from_ref(&n), point.clone());
    let right = context.apply("L.__init__", &[literal(&context, 1)], point.clone());
    let added = context.apply("L.__add__", &[left.clone(), right.clone()], point.clone());
    assert_eq!(added.to_string(), "(L(n) + L(1))");
    let reflected = context.apply("L.__radd__", &[left.clone(), n], point.clone());
    assert_eq!(reflected.to_string(), "(n + L(n))");
    let negated = context.apply("L.__neg__$1", std::slice::from_ref(&left), point);
    assert_eq!(negated.to_string(), "-L(n)");
    let compared = context.apply("L.__lt__", &[left.clone(), right], MetaTy::bool());
    assert_eq!(compared.to_string(), "(L(n) < L(1))");
    let method = context.apply("L.doubled", std::slice::from_ref(&left), MetaTy::int());
    assert_eq!(method.to_string(), "L.doubled(L(n))");
}

/// The casts between `Int`'s storage and `index` are a ring isomorphism on
/// the canonical polynomial, as the pin identifies them: they distribute
/// over `+` and `*`, a round trip cancels, a constant folds, and a residual
/// cast shows pulled outward (`assets/ok/mlir_index_parameter.mojo`). An
/// `Int` operand casts its storage, as `Int.__mlir_index__()` does.
#[test]
fn builtin_casts_distribute_and_cancel() {
    let context = ParamContext::shared();
    let k = int_param(&context, "h", 0, "k");
    let j = int_param(&context, "h", 1, "j");
    let to = |x: &ParamExpr| context.cast_to_builtin(x).expect("an Int casts");
    let from = |x: &ParamExpr| context.cast_from_builtin(x).expect("an index casts");
    let int = |x: &ParamExpr| context.int_of_index(x).expect("an index is an Int");
    let sum = infix(&context, InfixOp::Add, &k, &j);
    assert_eq!(to(&sum), infix(&context, InfixOp::Add, &to(&j), &to(&k)));
    let zero = infix(&context, InfixOp::Add, &k, &literal(&context, 0));
    assert_eq!(to(&zero), to(&k));
    assert_eq!(int(&to(&k)), k);
    let i = context.decl_ref(ParamId::new("g", 0), "i", MetaTy::value(Ty::index()));
    assert_eq!(to(&from(&i)), i);
    assert_eq!(to(&int(&i)), i);
    assert_eq!(
        from(&i).meta(),
        &MetaTy::value(crate::types::storage_ty(&Ty::int()))
    );
    assert_eq!(int(&i).meta(), &MetaTy::int());
    assert_eq!(
        to(&literal(&context, 3)).as_constant(),
        Some(&CtValue::Index(3))
    );
    assert_eq!(
        int(&to(&literal(&context, -7))).as_constant(),
        Some(&CtValue::Int(-7))
    );
    let incremented = infix(&context, InfixOp::Add, &k, &literal(&context, 1));
    let doubled = infix(&context, InfixOp::Mul, &k, &literal(&context, 2));
    assert_ne!(to(&incremented), to(&doubled));
    assert_eq!(to(&incremented).to_string(), "(k + 1).__mlir_index__()");
    assert_eq!(to(&k).to_string(), "k.__mlir_index__()");
    assert_eq!(int(&i).to_string(), "Int(mlir_value=i)");
    assert_eq!(from(&i).to_string(), "Int(mlir_value=i)._mlir_value");
    assert!(context.cast_to_builtin(&i).is_err());
}

/// An `Int`'s `_mlir_value` is its `!kgen.scalar<index>` storage, and the
/// `struct.extract` and `struct.create` between them are a ring isomorphism
/// on the canonical polynomial, so a builtin body's storage arithmetic
/// (`Self(mlir_value=pop.add(self._mlir_value, rhs._mlir_value))`) is the
/// `Int` arithmetic it implements, and `Int(mlir_value=(n +
/// 1).__mlir_index__())` is `n + 1`.
#[test]
fn int_storage_extract_and_create_are_inverse() {
    let context = ParamContext::shared();
    let storage = MetaTy::value(crate::types::storage_ty(&Ty::int()));
    let n = int_param(&context, "f", 0, "n");
    let m = int_param(&context, "f", 1, "m");
    let field = |x: &ParamExpr| {
        context
            .field(x, crate::ct::MLIR_VALUE_FIELD, storage.clone())
            .expect("an Int has a storage")
    };
    let create = |x: &ParamExpr| {
        context
            .scalar_from_storage(x)
            .expect("a storage is an Int's")
    };
    assert_eq!(field(&n).meta(), &storage);
    assert_eq!(field(&n).to_string(), "n._mlir_value");
    assert_eq!(create(&field(&n)), n);
    let sum = infix(&context, InfixOp::Add, &n, &m);
    let storage_sum = infix(&context, InfixOp::Add, &field(&n), &field(&m));
    assert_eq!(storage_sum.meta(), &storage);
    assert_eq!(field(&sum), storage_sum);
    assert_eq!(create(&storage_sum), sum);
    let incremented = infix(&context, InfixOp::Add, &n, &literal(&context, 1));
    let index = context.cast_to_builtin(&incremented).expect("an Int casts");
    assert_eq!(context.int_of_index(&index).expect("an index"), incremented);
    let three = context.constant(CtValue::Int(3)).expect("a constant");
    let closed = field(&three);
    assert_eq!(closed.meta(), &storage);
    assert_eq!(closed.as_constant(), Some(&CtValue::Int(3)));
    assert_eq!(create(&closed), three);
    let i = context.decl_ref(ParamId::new("g", 0), "i", MetaTy::value(Ty::index()));
    let created = context.int_of_index(&i).expect("an index");
    let doubled = infix(&context, InfixOp::Mul, &literal(&context, 2), &created);
    assert_eq!(
        field(&doubled),
        infix(
            &context,
            InfixOp::Mul,
            &literal(&context, 2),
            &context.cast_from_builtin(&i).expect("an index casts"),
        )
    );
    assert_eq!(doubled.to_string(), "2 * Int(mlir_value=i)");
}

/// A symbolic `IntLiteral` slot casts to `index` from the literal domain, as
/// `IntLiteral.__mlir_index__()` does at the pin, so a literal bound to it
/// later folds to the `index` an `Int` of the same value casts to
/// (`assets/ok/int_literal_index_constructor.mojo`).
#[test]
fn literal_slot_cast_folds_like_an_int_cast() {
    let context = ParamContext::shared();
    let value = context.decl_ref(
        ParamId::new("SL.__init__", 0),
        "value",
        MetaTy::value(Ty::int_literal_of(&0.into())),
    );
    let cast = context
        .cast_to_builtin(&value)
        .expect("an IntLiteral casts");
    assert_eq!(cast.meta(), &MetaTy::value(Ty::index()));
    let mut bindings = ParamBindings::new();
    bindings.bind(
        value.as_decl_ref().expect("a reference").id.clone(),
        literal(&context, 3),
    );
    let bound = context.replace(&cast, &bindings).expect("replacement");
    let three = context.constant(CtValue::Int(3)).expect("a constant");
    assert_eq!(
        bound,
        context.cast_to_builtin(&three).expect("an Int casts")
    );
}

fn ui8_code(context: &ParamContext, code: u8) -> ParamExpr {
    context
        .typed_constant(
            CtValue::Simd {
                dtype: Dtype::UInt8,
                lanes: vec![CtLane::Int(i128::from(code))],
            },
            &Ty::ui8(),
        )
        .expect("a code is a constant")
}

/// `pop.dtype.to_ui8` folds a closed `!kgen.dtype` to its code, a builtin
/// `ui8` as upstream's op yields, and `pop.dtype.from_ui8` folds the code
/// back to the dtype.
#[test]
fn dtype_code_folds_through_ui8() {
    let context = ParamContext::shared();
    let int32 = context
        .typed_constant(CtValue::Dtype(Dtype::Int32), &Ty::kgen_dtype())
        .expect("a dtype is a constant");
    let code = context
        .op(ParamOp::DtypeToUi8, std::slice::from_ref(&int32))
        .expect("a dtype has a code");
    assert_eq!(*code.meta(), MetaTy::value(Ty::ui8()));
    assert_eq!(code, ui8_code(&context, Dtype::Int32.code()));
    let dtype = context
        .op(ParamOp::DtypeFromUi8, &[code])
        .expect("the code names a dtype");
    assert_eq!(dtype, int32);
}

/// A code no `DType` member has does not fold to a dtype.
#[test]
fn dtype_from_unknown_code_is_an_error() {
    let context = ParamContext::shared();
    let codes: Vec<u8> = Dtype::ALL.iter().map(|dtype| dtype.code()).collect();
    let unknown = (0..=u8::MAX)
        .find(|code| !codes.contains(code))
        .expect("some byte is no dtype's code");
    assert!(
        context
            .op(ParamOp::DtypeFromUi8, &[ui8_code(&context, unknown)])
            .is_err()
    );
}

/// Over binders the dtype code ops and the `ui8` builtin casts are inverse
/// pairs, so a round trip through either is the identity.
#[test]
fn ui8_round_trips_are_the_identity() {
    let context = ParamContext::shared();
    let dtype = context.decl_ref(ParamId::new("f", 0), "d", MetaTy::value(Ty::kgen_dtype()));
    let code = context
        .op(ParamOp::DtypeToUi8, std::slice::from_ref(&dtype))
        .expect("a dtype has a code");
    assert_eq!(*code.meta(), MetaTy::value(Ty::ui8()));
    assert_eq!(
        context.op(ParamOp::DtypeFromUi8, std::slice::from_ref(&code)),
        Ok(dtype)
    );
    let storage = context
        .op(ParamOp::CastFromBuiltin, std::slice::from_ref(&code))
        .expect("a ui8 casts to its storage");
    assert_eq!(
        *storage.meta(),
        MetaTy::value(crate::types::kgen_simd_ty(Dtype::UInt8, 1))
    );
    assert_eq!(context.op(ParamOp::CastToBuiltin, &[storage]), Ok(code));
    assert!(
        context
            .op(ParamOp::CastFromBuiltin, &[ui8_code(&context, 7)])
            .expect("a constant casts")
            .as_constant()
            .is_some()
    );
}

/// A closed `pop.simd.and` over `!kgen.scalar<ui8>` storage keeps that
/// storage type, as a `pop` op yields its operands' type.
#[test]
fn closed_storage_and_keeps_its_storage_type() {
    let context = ParamContext::shared();
    let storage = crate::types::kgen_simd_ty(Dtype::UInt8, 1);
    let lane = |value: i128| {
        context
            .typed_constant(
                CtValue::Simd {
                    dtype: Dtype::UInt8,
                    lanes: vec![CtLane::Int(value)],
                },
                &storage,
            )
            .expect("a lane is a constant")
    };
    let masked = context
        .op(ParamOp::BitAnd, &[lane(139), lane(64)])
        .expect("storage lanes mask");
    assert_eq!(masked, lane(0x8b & 0x40));
    assert_eq!(*masked.meta(), MetaTy::value(storage));
}

/// `store_to_mem` over a constant is the frozen reference; over a binder
/// it is a reference node that replacement closes, and both show as their
/// referent, as the pin spells the call that passes them.
#[test]
fn store_to_mem_folds_closed_and_closes_on_replacement() {
    let context = ParamContext::shared();
    let ab = context
        .constant(CtValue::Str("ab".to_string()))
        .expect("a string is a constant");
    let frozen = context.store_to_mem(&ab).expect("a reference builds");
    assert_eq!(
        frozen.as_constant(),
        Some(&CtValue::StoreToMem(Box::new(CtValue::Str(
            "ab".to_string()
        ))))
    );
    assert_eq!(frozen.to_string(), ab.to_string());
    let n = int_param(&context, "f", 0, "n");
    let reference = context.store_to_mem(&n).expect("a reference builds");
    assert!(reference.as_constant().is_none());
    assert!(matches!(
        reference.meta().as_value().map(Ty::kind),
        Some(TyKind::Ref(reference)) if reference.referent == Ty::int()
    ));
    assert_eq!(reference.to_string(), "n");
    let mut bindings = ParamBindings::new();
    bindings.bind_name("n", literal(&context, 3));
    let closed = context.replace(&reference, &bindings).expect("replacement");
    assert!(matches!(
        closed.as_constant(),
        Some(CtValue::StoreToMem(referent)) if referent.to_string() == "3"
    ));
}

/// `load_from_mem` reads a frozen reference's referent and cancels a
/// `store_to_mem`; over an application typed by a reference it stays a
/// node typed by the referent, which an answered application closes.
#[test]
fn load_from_mem_reads_a_reference() {
    let context = ParamContext::shared();
    let two = literal(&context, 2);
    let frozen = context.store_to_mem(&two).expect("a reference builds");
    let read = context.load_from_mem(&frozen).expect("a read builds");
    assert_eq!(read.as_constant(), two.as_constant());
    let n = int_param(&context, "f", 0, "n");
    let stored = context.store_to_mem(&n).expect("a reference builds");
    assert_eq!(context.load_from_mem(&stored).expect("a read builds"), n);
    let reference = TyKind::Ref(crate::origin::RefTy {
        referent: Ty::int(),
        origin: crate::origin::Origin::Static,
        mutability: crate::origin::Mutability::Immutable,
        address_space: crate::types::AddressSpaceSlot::GENERIC,
    });
    let application = context.apply("get", &[n], MetaTy::value(reference.into()));
    let read = context.load_from_mem(&application).expect("a read builds");
    assert_eq!(read.meta(), &MetaTy::value(Ty::int()));
    assert_eq!(read.to_string(), "(load_from_mem get(n))");
    assert!(context.load_from_mem(&two).is_err());
    let answered = context
        .answer_applications(&read, &mut |_, _| {
            Ok(Some(CtValue::StoreToMem(Box::new(CtValue::Int(5)))))
        })
        .expect("the application answers");
    assert_eq!(answered.as_constant(), Some(&CtValue::Int(5)));
}

/// A reflection query the elaborator's oracle answers closes what sits
/// above it; one the oracle leaves stays a node, and an answer the closed
/// subject lacks is the instantiation's error.
#[test]
fn answered_reflection_closes_its_enclosing_expression() {
    let context = ParamContext::shared();
    let subject = context.decl_ref(ParamId::new("count", 0), "T", MetaTy::Type);
    let mut oracle = |_: &ParamExpr, query: &ReflectQuery| match query {
        ReflectQuery::FieldCount => Ok(Some(CtValue::Int(2))),
        ReflectQuery::FieldNames => Ok(Some(CtValue::Tuple(
            ["left", "right"]
                .map(|field| CtValue::Str(field.to_string()))
                .to_vec(),
        ))),
        ReflectQuery::FieldIndex(field) => Err(ParamError::Reflect(ReflectError::NoField {
            owner: "Pair".to_string(),
            field: field.clone(),
        })),
        _ => Ok(None),
    };

    let count = context.reflect_query(&subject, ReflectQuery::FieldCount);
    let two = infix(&context, InfixOp::Eq, &count, &literal(&context, 2));
    let answered = context
        .answer_reflections(&two, &mut oracle)
        .expect("answers");
    assert_eq!(answered.as_constant(), Some(&CtValue::Bool(true)));

    let names = context.reflect_query(&subject, ReflectQuery::FieldNames);
    let second = context
        .list_get(&names, &literal(&context, 1))
        .expect("element builds");
    let answered = context
        .answer_reflections(&second, &mut oracle)
        .expect("answers");
    assert_eq!(
        answered.as_constant(),
        Some(&CtValue::Str("right".to_string()))
    );

    let missing = context.reflect_query(&subject, ReflectQuery::FieldIndex("z".to_string()));
    assert_eq!(
        context
            .answer_reflections(&missing, &mut oracle)
            .map_err(|error| error.to_string()),
        Err("struct 'Pair' has no field named 'z'".to_string())
    );

    let kept = context
        .answer_reflections(&two, &mut |_, _| Ok(None))
        .expect("rebuilds");
    assert_eq!(kept, two);
}

/// A type member read the elaborator's oracle answers closes what sits
/// above it at the read's declared type; one the oracle leaves stays a
/// node, and replacing the subject's binder keeps the read until answered.
#[test]
fn answered_type_member_closes_its_enclosing_expression() {
    let context = ParamContext::shared();
    let subject = context.decl_ref(ParamId::new("read", 0), "T", MetaTy::Type);
    let member = context.type_member(&subject, "K", &[], MetaTy::int());
    let sum = infix(&context, InfixOp::Add, &member, &literal(&context, 3));
    assert_eq!(sum.to_string(), "T.K + 3");

    let answered = context
        .answer_type_members(&sum, &mut |_, name, _| {
            assert_eq!(name, "K");
            Ok(Some(
                context
                    .constant(CtValue::IntLiteral(IntLiteral::from(7)))
                    .expect("a literal is a constant"),
            ))
        })
        .expect("answers");
    assert_eq!(answered.as_constant(), Some(&CtValue::Int(10)));

    let kept = context
        .answer_type_members(&sum, &mut |_, _, _| Ok(None))
        .expect("rebuilds");
    assert_eq!(kept, sum);

    let mut bindings = ParamBindings::new();
    bindings.bind_type(
        ParamId::new("read", 0),
        TyKind::Struct(SymbolRef::new("A"), Vec::new()).into(),
    );
    let replaced = context.replace(&member, &bindings).expect("replaces");
    assert!(matches!(replaced.kind(), ParamKind::TypeMember { name, .. } if name == "K"));
}

#[test]
fn expanded_type_member_is_its_application_under_a_field_read() {
    let context = ParamContext::shared();
    let subject = context.decl_ref(ParamId::new("show", 0), "T", MetaTy::Type);
    let p = MetaTy::value(TyKind::Struct(SymbolRef::new("P"), Vec::new()).into());
    let member = context.type_member(&subject, "V", &[], p.clone());
    let read = context
        .field(&member, "a", MetaTy::int())
        .expect("a field read");

    let application = context.apply("P.__init__", &[literal(&context, 2)], p);
    let expanded = context
        .expand_type_members(&read, &mut |_, name, _| {
            assert_eq!(name, "V");
            Ok(Some(application.clone()))
        })
        .expect("expands");
    let ParamKind::Field { base, name } = expanded.kind() else {
        panic!("a field read stays one over its application, got `{expanded}`");
    };
    assert_eq!(name, "a");
    assert_eq!(*base, application);

    let kept = context
        .expand_type_members(&read, &mut |_, _, _| Ok(None))
        .expect("rebuilds");
    assert_eq!(kept, read);
}

#[test]
fn frozen_collection_parameter_projection() {
    let context = ParamContext::shared();
    // `List` stores an `Allocation` whose `ThinAllocation` holds the buffer.
    let list = |memory, size| CtValue::Struct {
        name: SymbolRef::new("List$mono$Int"),
        fields: vec![
            (
                "_storage".into(),
                CtValue::Struct {
                    name: SymbolRef::new("Allocation$mono$TInt"),
                    fields: vec![(
                        "_alloc".into(),
                        CtValue::Struct {
                            name: SymbolRef::new("ThinAllocation$mono$TInt"),
                            fields: vec![("_ptr".into(), CtValue::Pointer { memory, offset: 0 })],
                        },
                    )],
                },
            ),
            ("_len".into(), CtValue::Int(size)),
        ],
    };
    let value = list(Some(vec![Some(CtValue::Int(4)), None]), 1);
    assert!(value.is_closed_parameter_value());
    let parameter = context.constant(value).expect("frozen list");
    let zero = context.constant(CtValue::Int(0)).expect("index");
    assert_eq!(
        context
            .list_get(&parameter, &zero)
            .expect("element")
            .as_constant(),
        Some(&CtValue::Int(4))
    );
    assert_eq!(
        context
            .list_length(&parameter)
            .expect("length")
            .as_constant(),
        Some(&CtValue::Int(1))
    );
    assert_eq!(list(None, 0).comptime_iteration_elements(), Some(vec![]));
    assert!(
        list(Some(vec![None]), 1)
            .comptime_iteration_elements()
            .is_none()
    );
}

#[test]
fn type_comparison_is_a_bool_decided_by_type_identity() {
    let context = ParamContext::shared();
    let t = context.decl_ref(ParamId::new("g", 0), "T", MetaTy::Type);
    let int = context.type_shape(Ty::int());
    let same = infix(&context, InfixOp::Eq, &t, &int);
    assert_eq!(*same.meta(), MetaTy::bool());
    let mut bindings = ParamBindings::new();
    bindings.bind(ParamId::new("g", 0), int);
    let folded = context.replace(&same, &bindings).expect("replaces");
    assert_eq!(folded.as_constant(), Some(&CtValue::Bool(true)));

    let boxed = |name: &str, element: TyKind| -> Ty {
        TyKind::Struct(SymbolRef::new(name), vec![TyArg::Ty(element.into())]).into()
    };
    let minted = CtValue::Type(boxed("Box$mono$TInt", Ty::int().kind().clone()));
    let spelled = CtValue::Type(boxed("Box", Ty::int().kind().clone()));
    let other = CtValue::Type(boxed("Box", Ty::bool().kind().clone()));
    let fold = |left, right| fold::fold_infix(InfixOp::Eq, left, right).expect("folds");
    assert_eq!(fold(&minted, &spelled), CtValue::Bool(true));
    assert_eq!(fold(&minted, &other), CtValue::Bool(false));
}

/// The operand order reads structure: a constant precedes a binder, two
/// `DType`s order by code, two types by their Pliron types' names, and a
/// binder's spelling decides nothing.
#[test]
fn operands_order_by_structure() {
    let context = ParamContext::shared();
    let constant = |value| context.constant(value).expect("constant");
    let dtype = |dtype| constant(crate::types::dtype_value(dtype));
    let n = int_param(&context, "f", 0, "n");
    let renamed = ParamContext::shared().decl_ref(ParamId::new("f", 0), "z", MetaTy::int());
    let applied = |name| {
        let ty = TyKind::Struct(SymbolRef::new(name), vec![TyArg::Ty(Ty::bool())]);
        context.type_shape(ty.into())
    };
    let sorted = [
        constant(CtValue::Int(-3)),
        constant(CtValue::Int(2)),
        dtype(Dtype::Bool),
        dtype(Dtype::Float64),
        dtype(Dtype::Int8),
        context.type_shape(TyKind::KgenString.into()),
        applied("Aa"),
        applied("Ab"),
        n.clone(),
        int_param(&context, "f", 1, "k"),
        infix(&context, InfixOp::Add, &n, &literal(&context, 1)),
    ];
    for (left_at, left) in sorted.iter().enumerate() {
        for (right_at, right) in sorted.iter().enumerate() {
            assert_eq!(
                left.cmp(right),
                left_at.cmp(&right_at),
                "`{left}` and `{right}`"
            );
        }
    }
    assert_eq!(n.cmp(&renamed), Ordering::Equal);
    assert_eq!(renamed.cmp(&sorted[9]), Ordering::Less);
}

#[test]
fn ordering_is_not_defined_on_types() {
    let context = ParamContext::shared();
    let t = context.decl_ref(ParamId::new("k", 0), "T", MetaTy::Type);
    let int = context.type_shape(Ty::int());
    for op in [InfixOp::Lt, InfixOp::Le, InfixOp::Gt, InfixOp::Ge] {
        assert!(context.infix(op, &t, &int).is_err(), "{op:?} on types");
    }
    assert!(context.infix(InfixOp::Ne, &t, &int).is_ok());
}

fn int_decl(owner: &str, slot: usize, name: &str) -> crate::types::ParamDecl {
    crate::types::ParamDecl::Value {
        id: ParamId::new(owner, slot),
        name: name.to_string(),
        ty: Ty::int(),
        default: None,
        callable_default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    }
}

/// `Add[a: Int, b: Int] = a + b` read unapplied, upstream's `#kgen.gen`.
fn add_generator(context: &ParamContext) -> ParamExpr {
    let (a, b) = (
        int_param(context, "Add", 0, "a"),
        int_param(context, "Add", 1, "b"),
    );
    let body = infix(context, InfixOp::Add, &a, &b);
    context
        .constant(CtValue::Generator(Box::new(crate::ct::GeneratorValue {
            params: vec![int_decl("Add", 0, "a"), int_decl("Add", 1, "b")],
            body,
        })))
        .expect("a closed generator is a constant")
}

#[test]
fn bind_params_folds_a_constant_generator_and_binds_one_partially() {
    let context = ParamContext::shared();
    let add = add_generator(&context);
    let three = context.constant(CtValue::Int(3)).expect("a constant");
    let four = context.constant(CtValue::Int(4)).expect("a constant");
    let applied = context
        .bind_params(&add, &[Some(three.clone()), Some(four.clone())])
        .expect("every slot binds");
    assert_eq!(applied.as_i64(), Some(7));
    // Binding `a` alone is the generator over `b`.
    let partial = context
        .bind_params(&add, &[Some(three), None])
        .expect("a partial binding");
    let Some(CtValue::Generator(rest)) = partial.as_constant() else {
        panic!("expected a constant generator, got {partial}");
    };
    assert_eq!(rest.params.len(), 1);
    let applied = context
        .bind_params(&partial, &[Some(four)])
        .expect("the open slot binds");
    assert_eq!(applied.as_i64(), Some(7));
}

/// The type of `def twice[n: Int]() -> Int`: a generator over `n` whose
/// result is the function at the bound signature.
fn twice_ty() -> Ty {
    let TyKind::Func(func) = callable().kind().clone() else {
        unreachable!("`callable` builds a function type");
    };
    Ty::func_generator(crate::types::GenericFuncTy {
        decls: vec![int_decl("twice", 0, "n")],
        func: *func,
    })
}

#[test]
fn bind_params_folds_a_function_symbol_to_its_specialization() {
    let context = ParamContext::shared();
    let twice = context
        .constant_as(
            CtValue::FuncSymbol(crate::ct::FuncSymbolRef::bare("twice")),
            &twice_ty(),
        )
        .expect("a function's symbol is a constant");
    let four = context.constant(CtValue::Int(4)).expect("a constant");
    let applied = context
        .bind_params(&twice, &[Some(four)])
        .expect("every slot binds");
    assert_eq!(
        applied.as_constant(),
        Some(&CtValue::FuncSymbol(crate::ct::FuncSymbolRef {
            symbol: SymbolRef::new("twice"),
            arguments: vec![TyArg::value(CtValue::Int(4))],
        }))
    );
    assert!(
        context.bind_params(&twice, &[None]).is_err(),
        "a function binds every slot"
    );
}

#[test]
fn bind_params_keeps_a_generic_callable_binder_symbolic() {
    let context = ParamContext::shared();
    let binder = context.decl_ref(ParamId::new("run", 0), "f", MetaTy::value(twice_ty()));
    let four = context.constant(CtValue::Int(4)).expect("a constant");
    let applied = context
        .bind_params(&binder, &[Some(four)])
        .expect("every slot binds");
    assert!(matches!(applied.kind(), ParamKind::BindParams { .. }));
    assert!(matches!(
        applied.meta().as_value().map(Ty::kind),
        Some(TyKind::Func(_))
    ));
    let twice = context
        .constant_as(
            CtValue::FuncSymbol(crate::ct::FuncSymbolRef::bare("twice")),
            &twice_ty(),
        )
        .expect("a function's symbol is a constant");
    let mut bindings = ParamBindings::new();
    bindings.bind(ParamId::new("run", 0), twice);
    let folded = context
        .replace(&applied, &bindings)
        .and_then(|expr| context.fold(&expr))
        .expect("the binder's binding folds");
    assert_eq!(
        folded.as_constant(),
        Some(&CtValue::FuncSymbol(crate::ct::FuncSymbolRef {
            symbol: SymbolRef::new("twice"),
            arguments: vec![TyArg::value(CtValue::Int(4))],
        }))
    );
}

#[test]
fn bind_params_reads_a_bound_argument_outside_the_generator() {
    let context = ParamContext::shared();
    let add = add_generator(&context);
    // `Add[_, b=a]`: a generator owns its binders by position, so the
    // bound `b` reads an `a` of the enclosing scope, not the open slot, and
    // the binding stays a node until that `a` is bound.
    let a = int_param(&context, "Add", 0, "a");
    let partial = context
        .bind_params(&add, &[None, Some(a.clone())])
        .expect("a partial binding");
    assert!(matches!(partial.kind(), ParamKind::BindParams { .. }));
    let three = context.constant(CtValue::Int(3)).expect("a constant");
    let applied = context
        .bind_params(&partial, &[Some(three.clone())])
        .expect("the open slot binds");
    assert_eq!(applied, infix(&context, InfixOp::Add, &three, &a));
}

/// A partial binding reads what it binds in all it leaves: the result of a
/// generator still unbound, and an open parameter's default.
#[test]
fn a_partial_binding_is_read_in_what_it_leaves_open() {
    let context = ParamContext::shared();
    let a = int_param(&context, "G", 0, "a");
    let mut b = int_decl("G", 1, "b");
    if let crate::types::ParamDecl::Value { default, .. } = &mut b {
        *default = Some(a.clone());
    }
    let result = TyKind::Struct(SymbolRef::new("S"), vec![TyArg::expr(a)]);
    let ty = Ty::generator(vec![int_decl("G", 0, "a"), b], result.into());
    let g = context.decl_ref(ParamId::new("f", 0), "g", MetaTy::value(ty));
    let three = context.constant(CtValue::Int(3)).expect("a constant");
    let partial = context
        .bind_params(&g, &[Some(three.clone()), None])
        .expect("a partial binding");
    let rest = partial.meta().as_value().and_then(Ty::as_generator);
    let rest = rest.expect("a generator over the open slot");
    assert_eq!(
        rest.body,
        TyKind::Struct(SymbolRef::new("S"), vec![TyArg::value(CtValue::Int(3))])
    );
    assert!(matches!(
        rest.params.as_slice(),
        [crate::types::ParamDecl::Value { default: Some(default), .. }] if *default == three
    ));
}

/// A generator type inside another declares its parameters at the same slots,
/// so a binding of the outer one's names none of them.
#[test]
fn a_nested_generators_own_parameters_are_not_replaced() {
    let context = ParamContext::shared();
    let owner = crate::types::CONTRACT_BINDER_OWNER;
    let own = int_param(&context, owner, 0, "n");
    let result = TyKind::Struct(SymbolRef::new("S"), vec![TyArg::expr(own.clone())]);
    let inner = Ty::generator(vec![int_decl(owner, 0, "n")], result.into());
    let outer = TyKind::Struct(
        SymbolRef::new("P"),
        vec![TyArg::expr(own), TyArg::Ty(inner.clone())],
    );
    let mut bindings = ParamBindings::new();
    let three = context.constant(CtValue::Int(3)).expect("a constant");
    bindings.bind(ParamId::new(owner, 0), three);
    let replaced = crate::types::replace_parameters(&context, &outer.into(), &bindings, 0);
    let expected = vec![TyArg::value(CtValue::Int(3)), TyArg::Ty(inner)];
    assert_eq!(
        replaced,
        Ok(TyKind::Struct(SymbolRef::new("P"), expected).into())
    );
}

/// Upstream's `IndexDepthAdjuster` enters every attribute, a type and a
/// question asked of one among them.
#[test]
fn an_index_is_raised_inside_a_type_and_a_proposition() {
    let context = ParamContext::shared();
    let ts = context.decl_ref(ParamId::new("f", 0), "Ts", MetaTy::type_list());
    let build = |index: &ParamExpr| -> Vec<ParamExpr> {
        let element = context.list_get(&ts, index).expect("an element");
        let held = crate::types::DependentType::resolve(element.clone());
        let boxed = TyKind::Struct(SymbolRef::new("Box"), vec![TyArg::Ty(held)]);
        let lifecycle = crate::types::TrivialLifecycle::Copyable;
        vec![
            context.type_shape(boxed.clone().into()),
            context
                .select(vec![Ty::int(), boxed.into()], index)
                .expect("a selection"),
            context.conforms(&element, "Copyable").expect("a test"),
            context.trivial(lifecycle, &element).expect("a test"),
        ]
    };
    let raised = build(&context.index_ref(1, 0, MetaTy::int()));
    for (expr, raised) in build(&context.tabulate_index()).iter().zip(raised) {
        assert_eq!(context.shift(expr, Raise::indices(1)), Ok(raised), "{expr}");
    }
}

#[test]
fn bind_params_applies_a_member_read_and_waits_on_a_parameter() {
    let context = ParamContext::shared();
    let generator_ty = Ty::generator(
        vec![int_decl(crate::types::CONTRACT_BINDER_OWNER, 0, "Idx")],
        Ty::int(),
    );
    let subject = context.type_shape(
        TyKind::Param {
            binder: ParamRef {
                id: ParamId::new("f", 0),
                name: "T".into(),
            },
            bounds: vec!["HasGet".to_string()],
            callable_bound: None,
            trait_param: None,
        }
        .into(),
    );
    let member = context.type_member(&subject, "get", &[], MetaTy::value(generator_ty.clone()));
    let four = context.constant(CtValue::Int(4)).expect("a constant");
    let applied = context
        .bind_params(&member, &[Some(four.clone())])
        .expect("the member applies");
    assert!(matches!(applied.kind(), ParamKind::TypeMember { args, .. } if args.len() == 1));
    assert_eq!(*applied.meta(), MetaTy::int());
    // A generator parameter stays a node until it is bound.
    let g = context.decl_ref(ParamId::new("apply", 0), "G", MetaTy::value(generator_ty));
    let residual = context
        .bind_params(&g, &[Some(four)])
        .expect("a parameter applies");
    assert!(matches!(residual.kind(), ParamKind::BindParams { .. }));
    let mut bindings = ParamBindings::new();
    bindings.bind(ParamId::new("apply", 0), add_partially(&context));
    let replaced = context
        .replace(&residual, &bindings)
        .expect("the binding folds");
    assert_eq!(replaced.as_i64(), Some(14));
}

/// `Add[10, _]`, a one-parameter generator.
fn add_partially(context: &ParamContext) -> ParamExpr {
    let ten = context.constant(CtValue::Int(10)).expect("a constant");
    context
        .bind_params(&add_generator(context), &[Some(ten), None])
        .expect("a partial binding")
}

#[test]
fn type_name_queries_round_trip_their_spelling() {
    for query in [
        ReflectQuery::TypeName(TypeNameForm::Name {
            qualified_builtins: false,
        }),
        ReflectQuery::TypeName(TypeNameForm::Name {
            qualified_builtins: true,
        }),
        ReflectQuery::TypeName(TypeNameForm::Base),
    ] {
        assert_eq!(ReflectQuery::from_spelling(&query.to_string()), Some(query));
    }
}

/// A literal's `value` reads its type's `value` parameter, as upstream's
/// `StringLiteral[v].value` is `v`: a closed literal's folds to its text,
/// and a value of a symbolic `StringLiteral[v]` reads `v` itself.
#[test]
fn literal_value_reads_the_type_slot() {
    let context = ParamContext::shared();
    let kgen_string = MetaTy::value(TyKind::KgenString.into());
    let ab = context
        .constant(CtValue::Str("ab".to_string()))
        .expect("a string is a constant");
    assert_eq!(
        context
            .field(&ab, crate::ct::LITERAL_VALUE_MEMBER, kgen_string.clone())
            .expect("a literal's value"),
        context
            .constant(CtValue::KgenString("ab".to_string()))
            .expect("a KGEN string is a constant")
    );
    let v = context.decl_ref(ParamId::new("F", 0), "v", kgen_string.clone());
    let s = context.decl_ref(
        ParamId::new("F", 1),
        "s",
        MetaTy::value(Ty::string_literal_at(crate::types::TyArg::expr(v.clone()))),
    );
    assert_eq!(
        context
            .field(&s, crate::ct::LITERAL_VALUE_MEMBER, kgen_string)
            .expect("a literal's value"),
        v
    );
}

/// A `SIMD` parameter of `width` `int32` lanes and its storage read.
fn vector_param(
    context: &ParamContext,
    slot: usize,
    name: &str,
    width: i64,
) -> (ParamExpr, ParamExpr) {
    let storage = crate::types::kgen_simd_ty(Dtype::Int32, width);
    let vector = crate::types::storage_simd(&storage).expect("a storage's vector");
    let value = context.decl_ref(ParamId::new("f", slot), name, MetaTy::value(vector));
    let field = context
        .field(&value, crate::ct::MLIR_VALUE_FIELD, MetaTy::value(storage))
        .expect("a vector's storage");
    (value, field)
}

fn false_mask(context: &ParamContext, width: i64) -> ParamExpr {
    let lanes = usize::try_from(width).expect("a lane count");
    context
        .typed_constant(
            CtValue::Simd {
                dtype: Dtype::Bool,
                lanes: vec![CtLane::Bool(false); lanes],
            },
            &crate::types::kgen_simd_ty(Dtype::Bool, width),
        )
        .expect("a mask constant")
}

fn compare(
    context: &ParamContext,
    predicate: crate::mlir::CmpPredicate,
    left: &ParamExpr,
    right: &ParamExpr,
) -> ParamExpr {
    context
        .simd_cmp(predicate, left, right)
        .expect("two storages compare")
}

/// The `Bool` a `SIMD` comparison body creates from a reduction of `mask`,
/// `Bool(mlir_value=pop.simd.reduce_and(mask))`: the reduction is a
/// `!kgen.scalar<bool>`.
fn reduce(
    context: &ParamContext,
    reduction: crate::mlir::SimdReduction,
    mask: &ParamExpr,
) -> ParamExpr {
    let storage = context
        .simd_reduce(reduction, mask)
        .expect("a mask reduces");
    assert_eq!(storage.meta(), &BoolDomain::Storage.meta());
    let spelling = context.apply(
        "Bool.__init__",
        std::slice::from_ref(&storage),
        MetaTy::bool(),
    );
    context.struct_value(
        &[(crate::ct::MLIR_VALUE_FIELD.to_string(), storage)],
        &spelling,
    )
}

/// `pop.cmp` normalizes `gt`/`ge` to `lt`/`le` over swapped operands and
/// orders `eq`'s, and the `SIMD` dunders' reductions of it are the source
/// comparisons, as the pin folds them: `__eq__`'s `reduce_and(x.eq(y))` is
/// `v == w`, `__lt__`'s `reduce_or(x.lt(y).ne(0))` is `v < w`, and over
/// one lane `any_lane(v.ne(w))` is `v != w`.
#[test]
fn lane_compares_reduce_to_the_source_comparisons() {
    use crate::mlir::{CmpPredicate, SimdReduction};
    let context = ParamContext::shared();
    let (v, x) = vector_param(&context, 0, "v", 1);
    let (w, y) = vector_param(&context, 1, "w", 1);
    assert_eq!(
        compare(&context, CmpPredicate::Gt, &x, &y),
        compare(&context, CmpPredicate::Lt, &y, &x)
    );
    assert_eq!(
        compare(&context, CmpPredicate::Ge, &x, &y),
        compare(&context, CmpPredicate::Le, &y, &x)
    );
    assert_eq!(
        compare(&context, CmpPredicate::Eq, &x, &y),
        compare(&context, CmpPredicate::Eq, &y, &x)
    );
    let equal = compare(&context, CmpPredicate::Eq, &x, &y);
    for reduction in [SimdReduction::And, SimdReduction::Or] {
        assert_eq!(
            reduce(&context, reduction, &equal),
            infix(&context, InfixOp::Eq, &v, &w)
        );
    }
    let less = compare(&context, CmpPredicate::Lt, &x, &y);
    let truth = compare(&context, CmpPredicate::Ne, &less, &false_mask(&context, 1));
    assert_eq!(
        reduce(&context, SimdReduction::Or, &truth),
        infix(&context, InfixOp::Lt, &v, &w)
    );
    let unequal = compare(&context, CmpPredicate::Ne, &x, &y);
    assert_eq!(
        reduce(&context, SimdReduction::Or, &unequal),
        infix(&context, InfixOp::Ne, &v, &w)
    );
    // The bare reduction of `v.lt(w)` is not `v < w`, whose `__bool__`
    // the pin keeps; over one lane both reductions are one node.
    let any_less = reduce(&context, SimdReduction::Or, &less);
    assert_ne!(any_less, infix(&context, InfixOp::Lt, &v, &w));
    assert_eq!(any_less, reduce(&context, SimdReduction::And, &less));
}

/// Over a vector only the dunders' own shapes collapse: `reduce_and(x.eq(y))`
/// is `v == w`, but any lane of `v.ne(w)` is not `v != w`.
#[test]
fn vector_reductions_keep_other_shapes() {
    use crate::mlir::{CmpPredicate, SimdReduction};
    let context = ParamContext::shared();
    let (v, x) = vector_param(&context, 0, "v", 4);
    let (w, y) = vector_param(&context, 1, "w", 4);
    let equal = compare(&context, CmpPredicate::Eq, &x, &y);
    assert_eq!(
        reduce(&context, SimdReduction::And, &equal),
        infix(&context, InfixOp::Eq, &v, &w)
    );
    assert!(matches!(
        context
            .simd_reduce(SimdReduction::Or, &equal)
            .expect("a mask reduces")
            .kind(),
        ParamKind::Op {
            op: ParamOp::SimdReduceOr,
            ..
        }
    ));
    let unequal = compare(&context, CmpPredicate::Ne, &x, &y);
    assert_ne!(
        reduce(&context, SimdReduction::Or, &unequal),
        infix(&context, InfixOp::Ne, &v, &w)
    );
}

/// Closed operands fold: a NaN lane is `ne` to itself, as the pin's
/// compile-time folder answers, and a closed mask reduces.
#[test]
fn closed_lane_compares_fold() {
    use crate::mlir::{CmpPredicate, SimdReduction};
    let context = ParamContext::shared();
    let storage = crate::types::kgen_simd_ty(Dtype::Float32, 1);
    let nan = context
        .typed_constant(
            CtValue::Simd {
                dtype: Dtype::Float32,
                lanes: vec![CtLane::Float(f64::NAN.to_bits())],
            },
            &storage,
        )
        .expect("a storage constant");
    let unequal = compare(&context, CmpPredicate::Ne, &nan, &nan);
    assert_eq!(
        unequal.as_constant(),
        Some(&CtValue::Simd {
            dtype: Dtype::Bool,
            lanes: vec![CtLane::Bool(true)],
        })
    );
    assert_eq!(
        reduce(&context, SimdReduction::And, &unequal).as_bool(),
        Some(true)
    );
    assert_eq!(
        reduce(&context, SimdReduction::Or, &false_mask(&context, 4)).as_bool(),
        Some(false)
    );
}

/// The vector `Self(mlir_value=storage)` folds to: the struct value of
/// the one `_mlir_value` field, spelled as `spelling`'s type.
fn from_storage(context: &ParamContext, storage: &ParamExpr, spelling: &ParamExpr) -> ParamExpr {
    context.struct_value(
        &[(crate::ct::MLIR_VALUE_FIELD.to_string(), storage.clone())],
        spelling,
    )
}

/// A `pop` lane-arithmetic op over two vectors' storages, created as the
/// vector, is the operator over the vectors, as the pin folds
/// `SIMD.__add__`'s body: `v.__add__(w)` is `v + w`, `v.__neg__()` is
/// `-v`, and a nested `v.__add__(w).__mul__(v)` is `(v + w) * v`.
#[test]
fn lane_arithmetic_over_storages_is_the_vector_operator() {
    let context = ParamContext::shared();
    for width in [1, 4] {
        let (v, x) = vector_param(&context, 0, "v", width);
        let (w, y) = vector_param(&context, 1, "w", width);
        for op in [ParamOp::Add, ParamOp::Mul, ParamOp::Sub, ParamOp::BitAnd] {
            let storage = context.op(op, &[x.clone(), y.clone()]).expect("storages");
            assert_eq!(
                from_storage(&context, &storage, &v),
                context.op(op, &[v.clone(), w.clone()]).expect("vectors"),
            );
        }
        let negated = context
            .op(ParamOp::Neg, std::slice::from_ref(&x))
            .expect("a storage");
        assert_eq!(
            from_storage(&context, &negated, &v),
            context.neg(&v).expect("a vector")
        );
        let sum = from_storage(
            &context,
            &context.op(ParamOp::Add, &[x.clone(), y]).expect("storages"),
            &v,
        );
        let sum_storage = context
            .field(&sum, crate::ct::MLIR_VALUE_FIELD, x.meta().clone())
            .expect("a vector's storage");
        let product = context
            .op(ParamOp::Mul, &[sum_storage, x])
            .expect("storages");
        assert_eq!(
            from_storage(&context, &product, &v),
            infix(
                &context,
                InfixOp::Mul,
                &infix(&context, InfixOp::Add, &v, &w),
                &v
            )
        );
    }
}

/// Only the `pop` lane-arithmetic ops take a storage: `Pow` names no
/// `pop` op, and `Bool`'s connectives take no vector storage.
#[test]
fn storage_takes_only_lane_arithmetic() {
    let context = ParamContext::shared();
    let (_, x) = vector_param(&context, 0, "v", 1);
    let (_, y) = vector_param(&context, 1, "w", 1);
    assert!(!ParamOp::Pow.is_lane_arithmetic());
    assert!(context.op(ParamOp::Pow, &[x.clone(), y.clone()]).is_err());
    assert!(context.op(ParamOp::BoolAnd, &[x, y]).is_err());
}

/// An integer `Sub` is canonical in `op` as in `infix`: `v.__sub__(w)`
/// over `Int` is the polynomial `v - w` is.
#[test]
fn integer_sub_is_the_infix_difference() {
    let context = ParamContext::shared();
    let v = int_param(&context, "f", 0, "v");
    let w = int_param(&context, "f", 1, "w");
    assert_eq!(
        context
            .op(ParamOp::Sub, &[v.clone(), w.clone()])
            .expect("two Ints"),
        infix(&context, InfixOp::Sub, &v, &w)
    );
}

/// An integer literal beside a `SIMD` operand converts to the vector, as
/// the dunder's `rhs: Self` does: `v + 1` is `v.__add__(Int32(1))`, splat
/// across a vector's lanes.
#[test]
fn integer_literal_beside_a_vector_converts() {
    let context = ParamContext::shared();
    for width in [1, 4] {
        let (v, _) = vector_param(&context, 0, "v", width);
        let one = context
            .typed_constant(
                CtValue::Simd {
                    dtype: Dtype::Int32,
                    lanes: vec![CtLane::Int(1); usize::try_from(width).expect("a width")],
                },
                v.meta().as_value().expect("a value type"),
            )
            .expect("a vector constant");
        assert_eq!(
            infix(&context, InfixOp::Add, &v, &literal(&context, 1)),
            infix(&context, InfixOp::Add, &v, &one)
        );
    }
}

/// `Bool`'s `&`, `|`, and `^` (with `~b` and `not b` as `b ^ True`) are one
/// canonical form over a `Bool` and over its `!kgen.scalar<bool>` storage,
/// with the identities the pin folds and none it keeps: `b ^ b`, `b | ~b`,
/// and `b & c` against `b and c` stay apart.
#[test]
fn bool_operators_canonicalize_in_both_bool_domains() {
    let context = ParamContext::shared();
    let bools = bool_params(&context);
    let storages = bools.clone().map(|b| {
        context
            .field(&b, crate::ct::MLIR_VALUE_FIELD, BoolDomain::Storage.meta())
            .expect("a Bool's storage")
    });
    for ([b, c, d], domain) in [
        (bools.clone(), BoolDomain::Bool),
        (storages, BoolDomain::Storage),
    ] {
        let op = |op, operands: &[ParamExpr]| context.op(op, operands).expect("Bool operands");
        let truth = |value| context.bool_constant(domain, value).expect("a constant");
        let not = |x: &ParamExpr| op(ParamOp::BitXor, &[x.clone(), truth(true)]);
        let and = |x: &ParamExpr, y: &ParamExpr| op(ParamOp::BitAnd, &[x.clone(), y.clone()]);
        let or = |x: &ParamExpr, y: &ParamExpr| op(ParamOp::BitOr, &[x.clone(), y.clone()]);
        let xor = |x: &ParamExpr, y: &ParamExpr| op(ParamOp::BitXor, &[x.clone(), y.clone()]);
        assert_eq!(and(&b, &c), and(&c, &b));
        assert_eq!(or(&b, &c), or(&c, &b));
        assert_eq!(xor(&b, &c), xor(&c, &b));
        assert_eq!(and(&b, &and(&c, &d)), and(&and(&b, &c), &d));
        assert_eq!(xor(&xor(&b, &c), &d), xor(&d, &xor(&c, &b)));
        assert_eq!(and(&b, &b), b);
        assert_eq!(or(&b, &b), b);
        assert_eq!(and(&b, &truth(true)), b);
        assert_eq!(or(&b, &truth(false)), b);
        assert_eq!(and(&b, &truth(false)), truth(false));
        assert_eq!(or(&b, &truth(true)), truth(true));
        assert_eq!(not(&not(&b)), b);
        assert_eq!(and(&b, &not(&b)), truth(false));
        assert_eq!(and(&and(&b, &c), &not(&b)), truth(false));
        assert_ne!(or(&b, &not(&b)), truth(true));
        assert_ne!(xor(&b, &b), truth(false));
        assert_eq!(b.meta(), &domain.meta());
        assert_eq!(and(&b, &c).meta(), &domain.meta());
    }
    let [b, c, _] = &bools;
    assert_ne!(
        context
            .op(ParamOp::BitAnd, &[b.clone(), c.clone()])
            .expect("&"),
        context.infix(InfixOp::And, b, c).expect("and"),
    );
}

/// A `Bool`'s `_mlir_value` (`struct.extract`) and the `Bool` created from
/// a storage (`struct.create`) map `&`, `|`, `^`, and a `Cond`'s arms node
/// by node and are inverse: `pop.simd.and(b._mlir_value, c._mlir_value)`
/// created as a `Bool` is `b & c`, and a closed `Bool`'s storage is its
/// `#kgen.simd` constant.
#[test]
fn bool_storage_extract_and_create_are_inverse() {
    let context = ParamContext::shared();
    let [b, c, d] = bool_params(&context);
    let extract = |x: &ParamExpr| {
        context
            .field(x, crate::ct::MLIR_VALUE_FIELD, BoolDomain::Storage.meta())
            .expect("a Bool's storage")
    };
    let create = |s: &ParamExpr| {
        let spelling = context.apply("Bool.__init__", std::slice::from_ref(s), MetaTy::bool());
        context.struct_value(
            &[(crate::ct::MLIR_VALUE_FIELD.to_string(), s.clone())],
            &spelling,
        )
    };
    let and = context
        .op(ParamOp::BitAnd, &[b.clone(), c.clone()])
        .expect("&");
    let inverted = context.not(&b).expect("not");
    let selected = context
        .op(ParamOp::Cond, &[c.clone(), b.clone(), d])
        .expect("cond");
    let connective = context.infix(InfixOp::And, &b, &c).expect("and");
    for value in [&b, &and, &inverted, &selected, &connective] {
        assert_eq!(&create(&extract(value)), value);
        assert_eq!(extract(value).meta(), &BoolDomain::Storage.meta());
    }
    let storage_and = context
        .op(ParamOp::BitAnd, &[extract(&b), extract(&c)])
        .expect("pop.simd.and");
    assert_eq!(create(&storage_and), and);
    assert_eq!(extract(&and), storage_and);
    let truth = extract(&context.boolean(true));
    assert_eq!(BoolDomain::truth(&truth), Some(true));
    assert_eq!(truth.meta(), &BoolDomain::Storage.meta());
    assert_eq!(create(&truth), context.boolean(true));
}

/// Only the arm a conditional takes is replaced: the other may read past the
/// end of its list. An open condition replaces both.
#[test]
fn only_the_taken_arm_of_a_conditional_is_replaced() {
    let context = ParamContext::shared();
    let n = int_param(&context, "f", 0, "n");
    let ParamKind::DeclRef(id) = n.kind() else {
        unreachable!("a parameter reference")
    };
    let flags = context.value_list(&[context.boolean(true), context.boolean(false)]);
    let [_, b, m] = bool_params(&context);
    let element = context.list_get(&flags, &n).expect("an element");
    let within = infix(&context, InfixOp::Lt, &n, &literal(&context, 2));
    let past = context.not(&within).expect("not");
    let either = |and, left| context.short_circuit(and, left, &element).expect("a chain");
    let conditional = context
        .op(ParamOp::Cond, &[within.clone(), element.clone(), m])
        .expect("a conditional");
    let at = |value, expr: &ParamExpr| {
        let mut bindings = ParamBindings::new();
        bindings.bind(id.id.clone(), literal(&context, value));
        context.replace(expr, &bindings)
    };
    assert!(at(5, &element).is_err(), "the element is past the list");
    assert_eq!(at(1, &either(true, &within)), Ok(context.boolean(false)));
    assert_eq!(at(5, &either(true, &within)), Ok(context.boolean(false)));
    assert_eq!(at(0, &either(false, &past)), Ok(context.boolean(true)));
    assert_eq!(at(5, &either(false, &past)), Ok(context.boolean(true)));
    assert_eq!(at(0, &conditional), Ok(context.boolean(true)));
    assert!(at(5, &conditional).is_ok());

    let open = context
        .op(ParamOp::Cond, &[b, n.clone(), n.clone()])
        .and_then(|open| at(5, &open))
        .expect("both arms");
    let arms: Vec<_> = open.operands().iter().map(|arm| arm.as_i64()).collect();
    assert_eq!(arms, [None, Some(5), Some(5)]);
}

#[test]
fn answer_propositions_folds_the_operators_above_an_answered_proposition() {
    let context = ParamContext::shared();
    let subject = context.type_shape(
        TyKind::Param {
            binder: ParamRef {
                id: ParamId::new("f", 0),
                name: "T".into(),
            },
            bounds: vec!["AnyType".to_string()],
            callable_bound: None,
            trait_param: None,
        }
        .into(),
    );
    let copyable = context.conforms(&subject, "Copyable").expect("conforms_to");
    let trivial = context
        .trivial(TrivialLifecycle::Copyable, &subject)
        .expect("IsTriviallyCopyable");
    let not_copyable = context.not(&copyable).expect("not");
    let answered = context
        .answer_propositions(&not_copyable, &mut |_| Some(true))
        .expect("the answer folds");
    assert_eq!(answered.as_bool(), Some(false));
    let not_trivial = context.not(&trivial).expect("not");
    let answered = context
        .answer_propositions(&not_trivial, &mut |node| {
            matches!(node.kind(), ParamKind::Trivial { .. }).then_some(false)
        })
        .expect("the answer folds");
    assert_eq!(answered.as_bool(), Some(true));
    // A proposition the oracle leaves stays as it is.
    let left = context
        .answer_propositions(&not_copyable, &mut |_| None)
        .expect("nothing is answered");
    assert_eq!(left, not_copyable);
}

/// The type `AnyTrait[AnyType]`, `type_of(AnyType)`'s.
fn any_type_trait() -> MetaTy {
    MetaTy::value(TyKind::AnyTrait(vec!["AnyType".to_string()]).into())
}

/// The value arguments of the struct type `ty`.
fn struct_arguments(ty: &Ty) -> Vec<TyArg> {
    match ty.kind() {
        TyKind::Struct(_, arguments) => arguments.clone(),
        _ => Vec::new(),
    }
}

#[test]
fn a_value_argument_keeps_a_closed_declared_type() {
    let context = ParamContext::shared();
    let writable = CtValue::Trait(vec!["Writable".to_string()]);
    let typed = context
        .constant_typed(writable.clone(), any_type_trait())
        .expect("a closed trait is a constant");
    let argument = TyArg::expr(typed);
    assert_eq!(
        argument.as_expr().map(ParamExpr::meta),
        Some(&any_type_trait())
    );
    // The declared type is part of the argument's identity, as upstream
    // compares typed attributes.
    assert_ne!(argument, TyArg::value(writable));
    assert_eq!(argument, TyArg::pack_trait(vec!["Writable".to_string()]));

    // A rewrite keeps the declared type with the value.
    let pack: Ty = TyKind::Struct(crate::symbol_ref::SymbolRef::new("Pack"), vec![argument]).into();
    let erased = struct_arguments(&crate::types::erase_origins(&pack));
    assert_eq!(
        erased.first().and_then(TyArg::as_expr).map(ParamExpr::meta),
        Some(&any_type_trait())
    );
}

/// A value argument keeps a declared type naming a binder, and a
/// substitution rewrites that type with the value, as upstream's rewrites a
/// typed attribute's: a struct's argument under `types::substitute`, and a
/// constant or an unbound reference under a replacement.
#[test]
fn a_substitution_rewrites_a_value_argument_type_naming_a_binder() {
    let context = ParamContext::shared();
    let id = ParamId::new("f", 0);
    let binder: Ty = TyKind::Param {
        binder: ParamRef {
            id: id.clone(),
            name: "T".into(),
        },
        bounds: Vec::new(),
        callable_bound: None,
        trait_param: None,
    }
    .into();
    let declared = MetaTy::value(binder);
    let typed = context
        .constant_typed(CtValue::Int(4), declared.clone())
        .expect("a closed value is a constant");
    let argument = TyArg::expr(typed.clone());
    assert_eq!(argument.as_expr().map(ParamExpr::meta), Some(&declared));

    let boxed: Ty = TyKind::Struct(crate::symbol_ref::SymbolRef::new("Box"), vec![argument]).into();
    let subst = crate::types::TySubst::from([(id.clone(), Ty::int())]);
    let substituted = crate::types::substitute(&boxed, &subst);
    assert_eq!(
        struct_arguments(&substituted)
            .first()
            .and_then(TyArg::as_expr)
            .map(ParamExpr::meta),
        Some(&MetaTy::int())
    );

    let mut bindings = ParamBindings::new();
    bindings.bind_type(id, Ty::int());
    let replaced = context.replace(&typed, &bindings).expect("replaces");
    assert_eq!(replaced.meta(), &MetaTy::int());
    let reference = context.decl_ref(ParamId::new("f", 1), "v", declared);
    let replaced = context.replace(&reference, &bindings).expect("replaces");
    assert_eq!(replaced.meta(), &MetaTy::int());
    assert!(replaced.as_decl_ref().is_some());
}

/// An unsolved slot (upstream's `?`) names no binder: two of one meta-type
/// are one node, through an encoding too, as two unbound
/// origins are, and it is neither closed nor a free parameter.
#[test]
fn unsolved_slots_of_one_meta_type_are_one_node() {
    let unsolved = ParamContext::shared().unsolved(MetaTy::bool());
    let other = ParamContext::shared().unsolved(MetaTy::bool());
    assert_eq!(unsolved, other);
    assert_eq!(hash_of(&unsolved), hash_of(&other));
    assert_ne!(unsolved, ParamContext::shared().unsolved(MetaTy::int()));
    assert!(unsolved.is_unsolved());
    assert_eq!(unsolved.to_string(), "?");
    assert!(!unsolved.is_closed());
    assert!(unsolved.as_constant().is_none());
    assert_eq!(unsolved.free_parameters().len(), 0);
    let decoded: ParamExpr =
        postcard::from_bytes(&postcard::to_stdvec(&unsolved).expect("encode")).expect("decode");
    assert_eq!(decoded, unsolved);
    let own = ParamContext::shared().decl_ref(ParamId::new("S", 0), "mut", MetaTy::bool());
    assert_ne!(unsolved, own);
    assert!(!unsolved.leaves_open(&ParamId::new("S", 0)));
}

/// The raw decoder rebuilds a canonical node from its own meta-type and
/// kind without re-canonicalizing: equal, and spelled alike, even where
/// identity leaves the spelling out.
#[test]
fn decode_rebuilds_the_node() {
    let context = ParamContext::shared();
    let n = int_param(&context, "f", 0, "n");
    let sum = infix(&context, InfixOp::Add, &n, &literal(&context, 1));
    let point = MetaTy::value(TyKind::Struct(SymbolRef::new("L"), Vec::new()).into());
    let zero = context.constant(CtValue::Int(0)).expect("constant");
    let spelling = context.apply("L.__init__$2", &[n.clone(), zero], point);
    let value = context.struct_value(&[("v".to_string(), n)], &spelling);
    for expr in [sum, value] {
        let decoded = context.decode(expr.meta().clone(), expr.kind().clone());
        assert_eq!(decoded, expr);
        assert_eq!(decoded.to_string(), expr.to_string());
    }
}

/// `param_list.get` of a `kgen.rebind` of one list of types to another is
/// the operand list's element, typed by the rebound list's trait: the rebind
/// retypes the list, not its types (`_ldexp_impl`'s rebound tabulation).
#[test]
fn a_rebound_type_list_gets_its_operands_element() {
    let context = ParamContext::shared();
    let pack = context.decl_ref(ParamId::new("S", 0), "Ts", MetaTy::type_pack_of(&[], None));
    let space = crate::types::AddressSpaceSlot::Known(0);
    let pointers = context.list_pointer_map(&pack, space).expect("a pack maps");
    let any: Ty = TyKind::Trait(vec!["AnyType".to_string()]).into();
    let target = context.type_shape(TyKind::ParamList(any.clone()).into());
    let rebound = context
        .op(ParamOp::Rebind, &[target, pointers.clone()])
        .expect("a rebind builds");
    assert!(
        matches!(
            rebound.kind(),
            ParamKind::Op {
                op: ParamOp::Rebind,
                ..
            }
        ),
        "{rebound}"
    );
    let i = int_param(&context, "f", 0, "i");
    let element = context.list_get(&rebound, &i).expect("an element");
    assert!(
        !matches!(element.kind(), ParamKind::ListGet { .. }),
        "{element}"
    );
    assert_eq!(
        Ok(element),
        context.list_get_as(&pointers, &i, Some(&MetaTy::Trait(any)))
    );
}

/// `kgen.rebind` of a value already at its result type is the value, as
/// upstream folds it; any other stays a node at the result type, which a
/// replacement collapses once the binder it names closes to that type, and
/// a closed mismatch stays a node for the instance to judge.
#[test]
fn rebind_folds_to_its_operand_once_the_types_agree() {
    let context = ParamContext::shared();
    let int = context.type_shape(Ty::int());
    let n = int_param(&context, "f", 0, "n");
    assert_eq!(
        context
            .op(ParamOp::Rebind, &[int.clone(), n.clone()])
            .expect("a rebind builds"),
        n
    );

    let id = ParamId::new("g", 0);
    let binder: Ty = TyKind::Param {
        binder: ParamRef {
            id: id.clone(),
            name: "T".into(),
        },
        bounds: Vec::new(),
        callable_bound: None,
        trait_param: None,
    }
    .into();
    let v = context.decl_ref(ParamId::new("g", 1), "v", MetaTy::value(binder));
    let rebound = context
        .op(ParamOp::Rebind, &[int.clone(), v])
        .expect("a rebind builds");
    assert!(matches!(
        rebound.kind(),
        ParamKind::Op {
            op: ParamOp::Rebind,
            ..
        }
    ));
    assert_eq!(rebound.meta(), &MetaTy::int());
    assert_eq!(rebound.to_string(), "rebind[Int](v)");
    let mut bindings = ParamBindings::new();
    bindings.bind_type(id, Ty::int());
    let replaced = context.replace(&rebound, &bindings).expect("replaces");
    assert!(replaced.as_decl_ref().is_some());
    assert_eq!(replaced.meta(), &MetaTy::int());

    let flag = context
        .constant(CtValue::Bool(true))
        .expect("a closed value is a constant");
    let mismatch = context
        .op(ParamOp::Rebind, &[int, flag])
        .expect("a closed mismatch builds");
    assert!(matches!(
        mismatch.kind(),
        ParamKind::Op {
            op: ParamOp::Rebind,
            ..
        }
    ));
    assert_eq!(mismatch.meta(), &MetaTy::int());
}

#[test]
fn variadic_to_array_folds_a_closed_list_and_sizes_an_open_one() {
    let context = ParamContext::shared();
    let closed = context
        .constant(CtValue::Tuple(vec![
            CtValue::Int(4),
            CtValue::Int(5),
            CtValue::Int(6),
        ]))
        .expect("closed list");
    let array = context
        .variadic_to_array(&Ty::int(), &closed)
        .expect("closed array");
    assert_eq!(
        array.as_constant(),
        Some(&CtValue::PopArray {
            element: Ty::int(),
            elements: vec![CtValue::Int(4), CtValue::Int(5), CtValue::Int(6)],
        })
    );
    let open = context.decl_ref(
        ParamId::new("f", 0),
        "values",
        MetaTy::ParamList(Box::new(MetaTy::int())),
    );
    let array = context
        .variadic_to_array(&Ty::int(), &open)
        .expect("open array");
    assert!(array.as_constant().is_none());
    let Some(TyKind::PopArray { size, element }) = array.meta().as_value().map(Ty::kind) else {
        panic!("a `!pop.array` meta-type, got {}", array.meta());
    };
    assert_eq!(*element, Ty::int());
    assert!(size.known().is_none(), "{}", array.meta());
    let mut bindings = ParamBindings::new();
    bindings.bind_name("values", closed);
    let replaced = context.replace(&array, &bindings).expect("replacement");
    assert!(matches!(
        replaced.as_constant(),
        Some(CtValue::PopArray { elements, .. }) if elements.len() == 3
    ));
}
