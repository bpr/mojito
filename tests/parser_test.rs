use mojito::ast::{
    AccessEntry, AccessKind, ArgConvention, BindingMode, Capture, CaptureKind, CollectionKind,
    ComprehensionClause, Condition, Decorator, DestructureTarget, DestructureTargetKind,
    ExceptClause, ExceptHead, Expr, ExprKind, FnParam, FunctionTypeExpr, FunctionTypeParam,
    ImportName, ImportNames, InfixOp, KwArg, MatchPattern, MatchPatternKind, Method, Param,
    ParamArg, ParamKind, PrefixOp, SequencePattern, SequenceTarget, Stmt, StmtKind, StructComptime,
    SubscriptArg, SumKind, TStringPart, TraitComptime, TraitMethod, TypeParam, UncheckedAccess,
    WithItem,
};
use mojito::{FloatLiteral, Lexer, Parser, parse_diagnostics};

/// Box an `ExprKind` into a `Box<Expr>` child (dummy span; equality ignores it).
fn bx(kind: ExprKind) -> Box<Expr> {
    Box::new(Expr::from(kind))
}

/// The `@fieldwise_init` decorator, as it appears in a parsed struct's list.
fn fieldwise_deco() -> Decorator {
    Decorator {
        path: vec!["fieldwise_init".into()],
        args: vec![],
        kwargs: vec![],
    }
}

/// A plain (regular, no-default, no-convention) function parameter.
fn fnparam(name: &str, ty: &str) -> FnParam {
    FnParam {
        name: name.into(),
        ty: *ident(ty),
        default: None,
        kind: ParamKind::Regular,
        convention: None,
        origin: None,
    }
}

fn iname(name: &str, alias: Option<&str>) -> ImportName {
    ImportName {
        name: name.into(),
        alias: alias.map(Into::into),
    }
}

fn parse(source: &str) -> Vec<Stmt> {
    let mut parser = Parser::new(Lexer::new(source));
    parser.parse_program().expect("parse error")
}

/// The names a conformance or refinement list's entries spell.
fn names(entries: &[Expr]) -> Vec<&str> {
    mojito::ast::trait_entry_names(entries).collect()
}

/// Parse a single bare-expression statement and return its expression.
fn parse_expr(source: &str) -> Expr {
    let stmts = parse(source);
    assert_eq!(stmts.len(), 1, "expected exactly one statement");
    match stmts.into_iter().next().unwrap().kind {
        StmtKind::Expr(expr) => expr,
        other => panic!("expected an expression statement, got {other:?}"),
    }
}

/// A target declaring `name` with `mode`.
fn declared(name: &str, mode: BindingMode) -> DestructureTarget {
    DestructureTarget::from(DestructureTargetKind::Declare {
        name: name.into(),
        mode,
    })
}

fn int(n: i64) -> Box<Expr> {
    bx(ExprKind::Int(n.into()))
}

fn int_expr(n: i64) -> Expr {
    Expr::from(ExprKind::Int(n.into()))
}

fn float_literal(n: f64) -> FloatLiteral {
    FloatLiteral::from_f64(n).expect("finite float literal")
}

fn ident(name: &str) -> Box<Expr> {
    bx(ExprKind::Identifier(name.into()))
}

#[test]
fn product_binds_tighter_than_sum() {
    // 1 + 2 * 3  ==  1 + (2 * 3)
    assert_eq!(
        parse_expr("1 + 2 * 3"),
        Expr::from(ExprKind::Infix(
            InfixOp::Add,
            int(1),
            bx(ExprKind::Infix(InfixOp::Mul, int(2), int(3)))
        ))
    );
}

#[test]
fn parentheses_override_precedence() {
    // (1 + 2) * 3
    assert_eq!(
        parse_expr("(1 + 2) * 3"),
        Expr::from(ExprKind::Infix(
            InfixOp::Mul,
            bx(ExprKind::Infix(InfixOp::Add, int(1), int(2))),
            int(3)
        ))
    );
}

#[test]
fn subtraction_is_left_associative() {
    // 1 - 2 - 3  ==  (1 - 2) - 3
    assert_eq!(
        parse_expr("1 - 2 - 3"),
        Expr::from(ExprKind::Infix(
            InfixOp::Sub,
            bx(ExprKind::Infix(InfixOp::Sub, int(1), int(2))),
            int(3)
        ))
    );
}

#[test]
fn shifts_bind_tighter_than_bitwise_operators() {
    // a << 1 | b >> 1  ==  (a << 1) | (b >> 1)
    assert_eq!(
        parse_expr("a << 1 | b >> 1"),
        Expr::from(ExprKind::Infix(
            InfixOp::BitOr,
            bx(ExprKind::Infix(InfixOp::Shl, ident("a"), int(1))),
            bx(ExprKind::Infix(InfixOp::Shr, ident("b"), int(1)))
        ))
    );
}

#[test]
fn bitwise_levels_nest_between_comparison_and_sum() {
    // a | b ^ c & d + 1 == e  ==  (a | (b ^ (c & (d + 1)))) == e
    assert_eq!(
        parse_expr("a | b ^ c & d + 1 == e"),
        Expr::from(ExprKind::Infix(
            InfixOp::Eq,
            bx(ExprKind::Infix(
                InfixOp::BitOr,
                ident("a"),
                bx(ExprKind::Infix(
                    InfixOp::BitXor,
                    ident("b"),
                    bx(ExprKind::Infix(
                        InfixOp::BitAnd,
                        ident("c"),
                        bx(ExprKind::Infix(InfixOp::Add, ident("d"), int(1)))
                    ))
                ))
            )),
            ident("e")
        ))
    );
}

#[test]
fn unary_minus_binds_tighter_than_sum() {
    // -a + 1  ==  (-a) + 1
    assert_eq!(
        parse_expr("-a + 1"),
        Expr::from(ExprKind::Infix(
            InfixOp::Add,
            bx(ExprKind::Prefix(PrefixOp::Neg, ident("a"))),
            int(1)
        ))
    );
}

#[test]
fn unary_plus_binds_tighter_than_product() {
    // +a * 2  ==  (+a) * 2
    assert_eq!(
        parse_expr("+a * 2"),
        Expr::from(ExprKind::Infix(
            InfixOp::Mul,
            bx(ExprKind::Prefix(PrefixOp::Pos, ident("a"))),
            int(2)
        ))
    );
}

#[test]
fn bracketed_mlir_attr_is_one_application_of_its_pieces() {
    // One piece or several, `__mlir_attr[...]` is one bracket whose
    // operands are its pieces, each backtick piece an identifier argument.
    for source in ["__mlir_attr[`9 : index`]", "__mlir_attr[`8`, ` : index`]"] {
        let expression = parse_expr(source);
        let Some((name, args)) = expression.bracket_application() else {
            panic!("{source} is not a bracket application");
        };
        assert_eq!(name, "__mlir_attr");
        assert!(
            args.iter().all(|arg| matches!(
                arg,
                ParamArg::Value(Expr {
                    kind: ExprKind::Identifier(_),
                    ..
                })
            )),
            "{args:?}"
        );
    }
}

#[test]
fn self_construction_is_a_bracket_value_operand() {
    // `HookFor[Self()]`: `Self(` opens a construction, a value argument, as
    // `Int(` does, never a type followed by a stray parenthesis.
    let expression = parse_expr("H[Self(3), n=Self()]");
    assert!(matches!(expression.kind, ExprKind::MultiIndex { .. }));
    let Some((name, args)) = expression.bracket_application() else {
        panic!("not a bracket application");
    };
    assert_eq!(name, "H");
    let constructs_self = |arg: &ParamArg| matches!(arg, ParamArg::Value(Expr { kind: ExprKind::Call { name, .. }, .. }) if name == "Self");
    assert!(constructs_self(&args[0]), "{args:?}");
    assert!(
        matches!(&args[1], ParamArg::Named { name, value } if name == "n" && constructs_self(value)),
        "{args:?}"
    );
}

#[test]
fn not_binds_looser_than_comparison() {
    // not a == b  ==  not (a == b)
    assert_eq!(
        parse_expr("not a == b"),
        Expr::from(ExprKind::Prefix(
            PrefixOp::Not,
            bx(ExprKind::Infix(InfixOp::Eq, ident("a"), ident("b")))
        ))
    );
}

#[test]
fn or_is_looser_than_and() {
    // a or b and c  ==  a or (b and c)
    assert_eq!(
        parse_expr("a or b and c"),
        Expr::from(ExprKind::Infix(
            InfixOp::Or,
            ident("a"),
            bx(ExprKind::Infix(InfixOp::And, ident("b"), ident("c")))
        ))
    );
}

#[test]
fn parses_call_with_args() {
    assert_eq!(
        parse_expr("f(1, a)"),
        Expr::from(ExprKind::Call {
            name: "f".into(),
            param_args: vec![],
            args: vec![int_expr(1), Expr::from(ExprKind::Identifier("a".into()))],
            kwargs: vec![],
        })
    );
}

#[test]
fn parses_struct_with_field_and_method() {
    let stmts = parse(
        "@fieldwise_init\nstruct Point:\n    var x: Int\n\n    def get(self) -> Int:\n        return self.x\n",
    );
    assert_eq!(
        stmts[0],
        Stmt::from(StmtKind::Struct {
            name: "Point".into(),
            decorators: vec![fieldwise_deco()],
            type_params: vec![],
            conforms: vec![],
            callable_conformance: None,
            conformance_conditions: vec![],
            conformance_opt_outs: vec![],
            where_clauses: Vec::new(),
            fields: vec![Param {
                name: "x".into(),
                ty: *ident("Int")
            }],
            associated: vec![],
            methods: vec![Method {
                ret_reference: None,
                where_clauses: Vec::new(),
                accesses: None,
                type_params: vec![],
                name: "get".into(),
                has_self: true,
                self_convention: None,
                self_origin: None,
                self_type: None,
                receiver_index: 0,
                decorators: vec![],
                params: vec![],
                positional_only: None,
                keyword_only: None,
                raises: false,
                raises_type: None,
                ret: Some(*ident("Int")),
                body: vec![Stmt::from(StmtKind::Return(Some(Expr::from(
                    ExprKind::Member {
                        object: ident("self"),
                        field: "x".into(),
                    }
                ))))],
                provenance: mojito::ast::MethodProvenance::Source,
            }],
            fieldwise_init: true,
            enum_cases: None,
        })
    );
}

#[test]
fn parses_member_access_and_method_call() {
    assert_eq!(
        parse_expr("p.x"),
        Expr::from(ExprKind::Member {
            object: ident("p"),
            field: "x".into()
        })
    );
    assert_eq!(
        parse_expr("p.move(1, a)"),
        Expr::from(ExprKind::MethodCall {
            object: ident("p"),
            method: "move".into(),
            args: vec![int_expr(1), Expr::from(ExprKind::Identifier("a".into()))],
            kwargs: vec![],
        })
    );
}

#[test]
fn member_access_chains_left_to_right() {
    // a.b.c  ==  (a.b).c
    assert_eq!(
        parse_expr("a.b.c"),
        Expr::from(ExprKind::Member {
            object: bx(ExprKind::Member {
                object: ident("a"),
                field: "b".into()
            }),
            field: "c".into(),
        })
    );
}

#[test]
fn power_is_right_associative_and_binds_tighter_than_unary_minus() {
    // 2 ** 3 ** 2  ==  2 ** (3 ** 2)
    assert_eq!(
        parse_expr("2 ** 3 ** 2"),
        Expr::from(ExprKind::Infix(
            InfixOp::Pow,
            int(2),
            bx(ExprKind::Infix(InfixOp::Pow, int(3), int(2))),
        ))
    );
    // -2 ** 2  ==  -(2 ** 2)
    assert_eq!(
        parse_expr("-2 ** 2"),
        Expr::from(ExprKind::Prefix(
            PrefixOp::Neg,
            bx(ExprKind::Infix(InfixOp::Pow, int(2), int(2))),
        ))
    );
}

#[test]
fn floor_div_and_mod_have_product_precedence() {
    // 1 + 6 // 4 % 3  ==  1 + ((6 // 4) % 3)
    assert_eq!(
        parse_expr("1 + 6 // 4 % 3"),
        Expr::from(ExprKind::Infix(
            InfixOp::Add,
            int(1),
            bx(ExprKind::Infix(
                InfixOp::Mod,
                bx(ExprKind::Infix(InfixOp::FloorDiv, int(6), int(4))),
                int(3),
            )),
        ))
    );
}

#[test]
fn parses_float_literal_and_division() {
    // 1.0 / 2.0 + 3  ==  (1.0 / 2.0) + 3   ('/' has product precedence)
    assert_eq!(
        parse_expr("1.0 / 2.0 + 3"),
        Expr::from(ExprKind::Infix(
            InfixOp::Add,
            bx(ExprKind::Infix(
                InfixOp::Div,
                bx(ExprKind::Float(float_literal(1.0))),
                bx(ExprKind::Float(float_literal(2.0))),
            )),
            int(3),
        ))
    );
}

#[test]
fn parses_uint_and_float64_annotations() {
    assert_eq!(
        parse("var u: UInt = UInt(0)")[0],
        Stmt::from(StmtKind::VarDecl {
            name: "u".into(),
            ty: Some(*ident("UInt")),
            value: Expr::from(ExprKind::Call {
                name: "UInt".into(),
                param_args: vec![],
                args: vec![int_expr(0)],
                kwargs: vec![]
            }),
        })
    );
    assert_eq!(
        parse("var f: Float64 = 3.5")[0],
        Stmt::from(StmtKind::VarDecl {
            name: "f".into(),
            ty: Some(*ident("Float64")),
            value: Expr::from(ExprKind::Float(float_literal(3.5))),
        })
    );
}

#[test]
fn parses_empty_parameter_list_annotation() {
    assert!(matches!(
        &parse("var t: Tuple[] = ()")[0].kind,
        StmtKind::VarDecl { ty: Some(ty), .. }
            if *ty == parse_expr("Tuple[]")
    ));
}

#[test]
fn annotation_slots_store_the_annotation_expression() {
    let kind = |stmt: &Stmt| match &stmt.kind {
        StmtKind::VarDecl { ty: Some(ty), .. } | StmtKind::Comptime { ty: Some(ty), .. } => {
            ty.kind.clone()
        }
        other => panic!("expected an annotated declaration, got {other:?}"),
    };
    let statements = parse("var x: Int = 1\ncomptime N: Int = 2\n");
    assert_eq!(kind(&statements[0]), ExprKind::Identifier("Int".into()));
    assert_eq!(kind(&statements[1]), ExprKind::Identifier("Int".into()));
    let StmtKind::Trait {
        comptime_members, ..
    } = &parse("trait Holder:\n    comptime Element: Copyable & Movable\n")[0].kind
    else {
        panic!("expected a trait");
    };
    assert!(matches!(
        comptime_members[0].ty.kind,
        ExprKind::Infix(InfixOp::BitAnd, ..)
    ));
    let StmtKind::Struct {
        fields, enum_cases, ..
    } = &parse("union Shape:\n    case circle(Float64)\n")[0].kind
    else {
        panic!("expected a union");
    };
    assert_eq!(fields.as_slice(), []);
    let payload = &enum_cases.as_ref().expect("cases")[0].payload;
    assert_eq!(payload[0].kind, ExprKind::Identifier("Float64".into()));
    let StmtKind::Struct { fields, .. } =
        &parse("struct S[*Ts: AnyType]:\n    var t: Int\n    var u: Tuple[*Self.Ts]\n")[0].kind
    else {
        panic!("expected a struct");
    };
    assert_eq!(fields[0].ty.kind, ExprKind::Identifier("Int".into()));
    assert!(matches!(fields[1].ty.kind, ExprKind::Index { .. }));
}

#[test]
fn signature_annotation_slots_store_the_annotation_expression() {
    let statements = parse(
        "def f(x: Int, *xs: *Ts) raises E -> List[Int]:\n    pass\n\
         def h(ref x: Int) -> ref [x] Int:\n    return x\n\
         def g[F: def(Int) -> Int, n: Int if True else Int]():\n    pass\n",
    );
    let StmtKind::Def {
        params,
        ret,
        raises_type,
        ..
    } = &statements[0].kind
    else {
        panic!("expected a def");
    };
    assert_eq!(params[0].ty.kind, ExprKind::Identifier("Int".into()));
    assert_eq!(
        params[1].ty.kind,
        ExprKind::Spread(Box::new(ExprKind::Identifier("Ts".into()).into()))
    );
    assert!(matches!(
        ret.as_ref().map(|ret| &ret.kind),
        Some(ExprKind::Index { .. })
    ));
    assert_eq!(
        raises_type.as_ref().map(|error| &error.kind),
        Some(&ExprKind::Identifier("E".into()))
    );
    let StmtKind::Def {
        ret, ret_reference, ..
    } = &statements[1].kind
    else {
        panic!("expected a def");
    };
    assert_eq!(
        ret.as_ref().map(|ret| &ret.kind),
        Some(&ExprKind::Identifier("Int".into()))
    );
    assert!(matches!(ret_reference.as_deref(), Some([_])));
    let StmtKind::Def { type_params, .. } = &statements[2].kind else {
        panic!("expected a def");
    };
    assert!(matches!(
        type_params[0]
            .callable_bound
            .as_ref()
            .map(|bound| &bound.kind),
        Some(ExprKind::FunctionType(_))
    ));
    assert!(matches!(
        type_params[1].value_type.as_ref().map(|value| &value.kind),
        Some(ExprKind::IfExpr { .. })
    ));
    // An unannotated `out self` after other arguments is typed `Self`, as
    // the receiver's annotation expression.
    let StmtKind::Struct { methods, .. } = &parse(
        "struct S:\n    def __init__(x: Int, out self):\n        pass\n    def get(self) -> Int:\n        return 1\n",
    )[0]
    .kind
    else {
        panic!("expected a struct");
    };
    assert_eq!(
        methods[0].self_type.as_ref().map(|receiver| &receiver.kind),
        Some(&ExprKind::Identifier("Self".into()))
    );
    assert_eq!(
        methods[1].ret.as_ref().map(|ret| &ret.kind),
        Some(&ExprKind::Identifier("Int".into()))
    );
}

#[test]
fn a_sentinel_is_no_annotation() {
    for source in [
        "var x: ... = 1\n",
        "comptime N: ... = 1\n",
        "def f(x: ...):\n    pass\n",
        "def f() -> ...:\n    pass\n",
    ] {
        let mut parser = Parser::new(Lexer::new(source));
        let error = parser.parse_program().expect_err(source);
        assert!(
            error
                .to_string()
                .contains("expected a type, found an expression"),
            "{source}: {error}"
        );
    }
}

#[test]
fn parses_typed_var_decl() {
    assert_eq!(
        parse("var x: Int = 1 + 2")[0],
        Stmt::from(StmtKind::VarDecl {
            name: "x".into(),
            ty: Some(*ident("Int")),
            value: Expr::from(ExprKind::Infix(InfixOp::Add, int(1), int(2))),
        })
    );
}

#[test]
fn parses_def_signature_and_body() {
    let stmts = parse("def add(a: Int, b: Int) -> Int:\n    return a + b\n");
    assert_eq!(
        stmts[0],
        Stmt::from(StmtKind::Def {
            ret_reference: None,
            where_clauses: Vec::new(),
            accesses: None,
            name: "add".into(),
            decorators: vec![],
            type_params: vec![],
            params: vec![fnparam("a", "Int"), fnparam("b", "Int")],
            positional_only: None,
            keyword_only: None,
            captures: None,
            raises: false,
            raises_type: None,
            ret: Some(*ident("Int")),
            body: vec![Stmt::from(StmtKind::Return(Some(Expr::from(
                ExprKind::Infix(InfixOp::Add, ident("a"), ident("b"))
            ))))],
        })
    );
}

#[test]
fn parses_if_elif_else() {
    let stmts = parse("if a:\n    pass\nelif b:\n    pass\nelse:\n    pass\n");
    assert_eq!(
        stmts[0],
        Stmt::from(StmtKind::If {
            branches: vec![
                (
                    Condition::Expr(Expr::from(ExprKind::Identifier("a".into()))),
                    vec![Stmt::from(StmtKind::Pass)]
                ),
                (
                    Condition::Expr(Expr::from(ExprKind::Identifier("b".into()))),
                    vec![Stmt::from(StmtKind::Pass)]
                ),
            ],
            orelse: Some(vec![Stmt::from(StmtKind::Pass)]),
        })
    );
}

#[test]
fn parses_if_without_else() {
    let stmts = parse("if a:\n    pass\n");
    assert_eq!(
        stmts[0],
        Stmt::from(StmtKind::If {
            branches: vec![(
                Condition::Expr(Expr::from(ExprKind::Identifier("a".into()))),
                vec![Stmt::from(StmtKind::Pass)]
            )],
            orelse: None,
        })
    );
}

#[test]
fn parses_while() {
    let stmts = parse("while a:\n    pass\n");
    assert_eq!(
        stmts[0],
        Stmt::from(StmtKind::While {
            cond: Condition::Expr(Expr::from(ExprKind::Identifier("a".into()))),
            body: vec![Stmt::from(StmtKind::Pass)],
            orelse: None,
        })
    );
}

#[test]
fn parses_for_over_range() {
    let stmts = parse("for i in range(n):\n    pass\n");
    assert_eq!(
        stmts[0],
        Stmt::from(StmtKind::For {
            target: declared("i", BindingMode::Immutable),
            iter: Expr::from(ExprKind::Call {
                name: "range".into(),
                param_args: vec![],
                args: vec![Expr::from(ExprKind::Identifier("n".into()))],
                kwargs: vec![],
            }),
            body: vec![Stmt::from(StmtKind::Pass)],
            orelse: None,
        })
    );
}

#[test]
fn parses_var_loop_binding_and_collection_comprehensions() {
    let loop_statement = parse("for var item in values^:\n    pass\n");
    assert!(matches!(
        &loop_statement[0].kind,
        StmtKind::For {
            target,
            iter: Expr {
                kind: ExprKind::Transfer(_),
                ..
            },
            ..
        } if target.loop_binding() == Some(("item", BindingMode::Var))
    ));

    let statement =
        parse("var result = {x: x * y for x in range(3) for y in range(2) if y == 1}\n");
    let StmtKind::VarDecl { value, .. } = &statement[0].kind else {
        panic!("expected variable declaration");
    };
    let ExprKind::Comprehension {
        kind, key, clauses, ..
    } = &value.kind
    else {
        panic!("expected dictionary comprehension");
    };
    assert_eq!(*kind, CollectionKind::Dict);
    assert!(key.is_some());
    assert_eq!(clauses.len(), 3);
    assert!(matches!(
        &clauses[0],
        ComprehensionClause::For { target, .. }
            if target.loop_binding() == Some(("x", BindingMode::Immutable))
    ));
    assert!(matches!(
        &clauses[1],
        ComprehensionClause::For { target, .. }
            if target.loop_binding() == Some(("y", BindingMode::Immutable))
    ));
    assert!(matches!(clauses[2], ComprehensionClause::If(_)));
}

#[test]
fn parses_initializer_list_keyword_entries() {
    let ExprKind::InitializerList { args, kwargs } = parse_expr("{1, kw = 2, other=3,}\n").kind
    else {
        panic!("expected an initializer list");
    };
    assert_eq!(args.len(), 1);
    let names: Vec<_> = kwargs.iter().map(|kwarg| kwarg.name.as_str()).collect();
    assert_eq!(names, ["kw", "other"]);
    assert!(matches!(
        parse_expr("{mlir_value = v}\n").kind,
        ExprKind::InitializerList { ref args, ref kwargs } if args.is_empty() && kwargs.len() == 1
    ));
    // An equality is an entry, never a keyword.
    assert!(matches!(
        parse_expr("{a == 1}\n").kind,
        ExprKind::BraceLit(_)
    ));
    for source in ["{kw=1, 2}\n", "{a: 1, b=2}\n", "{a=1, b: 2}\n"] {
        let mut parser = Parser::new(Lexer::new(source));
        assert!(parser.parse_program().is_err(), "{source:?} parsed");
    }
}

#[test]
fn parses_explicit_reference_loop_bindings() {
    let loop_statement = parse("for ref item in values:\n    pass\n");
    assert!(matches!(
        &loop_statement[0].kind,
        StmtKind::For { target, .. }
            if target.loop_binding() == Some(("item", BindingMode::Ref))
    ));

    let statement = parse("var result = [item for ref item in values]\n");
    let StmtKind::VarDecl { value, .. } = &statement[0].kind else {
        panic!("expected variable declaration");
    };
    let ExprKind::Comprehension { clauses, .. } = &value.kind else {
        panic!("expected comprehension");
    };
    assert!(matches!(
        &clauses[0],
        ComprehensionClause::For { target, .. }
            if target.loop_binding() == Some(("item", BindingMode::Ref))
    ));
}

#[test]
fn parses_destructuring_loop_targets() {
    use DestructureTargetKind::{Discard, Place, Sequence, Tuple};
    let target_of = |source: &str| {
        let statements = parse(source);
        let StmtKind::For { target, .. } = &statements[0].kind else {
            panic!("expected a for statement in {source:?}");
        };
        target.clone()
    };
    let bind = |name: &str| declared(name, BindingMode::Immutable);
    let tuple = |items: Vec<DestructureTarget>| DestructureTarget::from(Tuple(items));
    let place = |source: &str| DestructureTarget::from(Place(parse_expr(&format!("{source}\n"))));

    assert_eq!(
        target_of("for a, b in xs:\n    pass\n"),
        tuple(vec![bind("a"), bind("b")])
    );
    assert_eq!(
        target_of("for (var a, _) in xs:\n    pass\n"),
        tuple(vec![
            declared("a", BindingMode::Var),
            DestructureTarget::from(Discard)
        ])
    );
    assert_eq!(
        target_of("for ref (a, b) in xs:\n    pass\n"),
        tuple(vec![
            declared("a", BindingMode::Ref),
            declared("b", BindingMode::Ref)
        ])
    );
    assert_eq!(
        target_of("for i, (var x, ref y) in xs:\n    pass\n"),
        tuple(vec![
            bind("i"),
            tuple(vec![
                declared("x", BindingMode::Var),
                declared("y", BindingMode::Ref)
            ])
        ])
    );
    assert_eq!(
        target_of("for [f, *rest] in xs:\n    pass\n"),
        DestructureTarget::from(Sequence(vec![
            SequenceTarget::Element(bind("f")),
            SequenceTarget::Star(bind("rest")),
        ]))
    );
    assert_eq!(
        target_of("for p.x, p.y in xs:\n    pass\n"),
        tuple(vec![place("p.x"), place("p.y")])
    );
    assert_eq!(target_of("for q[0] in xs:\n    pass\n"), place("q[0]"));
    assert_eq!(target_of("for (a) in xs:\n    pass\n"), bind("a"));

    let statement = parse("var r = [a for a, b in xs if b]\n");
    let StmtKind::VarDecl { value, .. } = &statement[0].kind else {
        panic!("expected variable declaration");
    };
    let ExprKind::Comprehension { clauses, .. } = &value.kind else {
        panic!("expected comprehension");
    };
    assert!(matches!(
        &clauses[0],
        ComprehensionClause::For { target, iter, unpack: None }
            if **target == tuple(vec![bind("a"), bind("b")])
                && iter.kind == ExprKind::Identifier("xs".into())
    ));
    assert!(matches!(clauses[1], ComprehensionClause::If(_)));
}

#[test]
fn rejects_malformed_loop_targets() {
    for source in [
        "for a, in xs:\n    pass\n",
        "for a, *b in xs:\n    pass\n",
        "for [a, *b, *c] in xs:\n    pass\n",
        "comptime for a, b in xs:\n    pass\n",
    ] {
        let mut parser = Parser::new(Lexer::new(source));
        assert!(parser.parse_program().is_err(), "{source:?} parsed");
    }
}

#[test]
fn parses_assignment() {
    assert_eq!(
        parse("x = 1 + 2")[0],
        Stmt::from(StmtKind::Assign {
            name: "x".into(),
            value: Expr::from(ExprKind::Infix(InfixOp::Add, int(1), int(2))),
        })
    );
}

#[test]
fn parses_break_and_continue() {
    let stmts = parse("while a:\n    break\n    continue\n");
    assert_eq!(
        stmts[0],
        Stmt::from(StmtKind::While {
            cond: Condition::Expr(Expr::from(ExprKind::Identifier("a".into()))),
            body: vec![Stmt::from(StmtKind::Break), Stmt::from(StmtKind::Continue)],
            orelse: None,
        })
    );
}

// --- Parameterization (generics) ---

#[test]
fn parses_a_keyword_only_marker_in_a_parameter_list() {
    let keyword_only = |source: &str| -> Vec<(String, bool)> {
        let stmts = parse(source);
        let StmtKind::Struct { type_params, .. } = &stmts[0].kind else {
            panic!("expected a struct, got {:?}", stmts[0]);
        };
        type_params
            .iter()
            .map(|param| (param.name.clone(), param.keyword_only))
            .collect()
    };
    assert_eq!(
        keyword_only("struct S[a: Int, *, b: Int]:\n    pass\n"),
        [("a".to_string(), false), ("b".to_string(), true)]
    );
    assert_eq!(
        keyword_only("struct S[*Ts: AnyType, c: Int]:\n    pass\n"),
        [("*Ts".to_string(), false), ("c".to_string(), true)]
    );
}

#[test]
fn parses_generic_struct_header_and_self_param_field() {
    let stmts = parse(
        "@fieldwise_init\nstruct Pair[T: Copyable & Movable]:\n    var left: Self.T\n    var right: Self.T\n",
    );
    assert_eq!(
        stmts[0],
        Stmt::from(StmtKind::Struct {
            name: "Pair".into(),
            decorators: vec![fieldwise_deco()],
            type_params: vec![TypeParam {
                value_type: None,
                name: "T".into(),
                bounds: vec![*ident("Copyable"), *ident("Movable")],
                callable_bound: None,
                infer_only: false,
                keyword_only: false,
                default: None,
            }],
            conforms: vec![],
            callable_conformance: None,
            conformance_conditions: vec![],
            conformance_opt_outs: vec![],
            where_clauses: Vec::new(),
            fields: vec![
                Param {
                    name: "left".into(),
                    ty: Expr::from(ExprKind::Member {
                        object: ident("Self"),
                        field: "T".into(),
                    })
                },
                Param {
                    name: "right".into(),
                    ty: Expr::from(ExprKind::Member {
                        object: ident("Self"),
                        field: "T".into(),
                    })
                },
            ],
            associated: vec![],
            methods: vec![],
            fieldwise_init: true,
            enum_cases: None,
        })
    );
}

#[test]
fn parses_generic_def_with_type_param_signature() {
    let stmts = parse("def id[T: AnyType](x: T) -> T:\n    return x\n");
    assert_eq!(
        stmts[0],
        Stmt::from(StmtKind::Def {
            ret_reference: None,
            where_clauses: Vec::new(),
            accesses: None,
            name: "id".into(),
            decorators: vec![],
            type_params: vec![TypeParam {
                value_type: None,
                name: "T".into(),
                bounds: vec![*ident("AnyType")],
                callable_bound: None,
                infer_only: false,
                keyword_only: false,
                default: None,
            }],
            params: vec![fnparam("x", "T")],
            positional_only: None,
            keyword_only: None,
            captures: None,
            raises: false,
            raises_type: None,
            ret: Some(*ident("T")),
            body: vec![Stmt::from(StmtKind::Return(Some(Expr::from(
                ExprKind::Identifier("x".into())
            ))))],
        })
    );
}

#[test]
fn parses_parameterized_type_annotation() {
    // `Pair[Int]` in a `var` annotation carries its bracket operand, one
    // expression the checker classifies.
    let stmts = parse("var p: Pair[Int] = q\n");
    match &stmts[0].kind {
        StmtKind::VarDecl { ty: Some(ty), .. } => {
            assert_eq!(
                ty,
                &Expr::from(ExprKind::Index {
                    object: ident("Pair"),
                    index: ident("Int"),
                })
            );
        }
        other => panic!("expected a var decl, got {other:?}"),
    }
}

#[test]
fn string_literal_application_is_a_named_type() {
    // A bare `StringLiteral` names the declared struct, as with arguments
    // it names the struct's application.
    let stmts = parse("var a: StringLiteral = q\nvar b: StringLiteral[v] = q\n");
    let annotation = |stmt: &Stmt| match &stmt.kind {
        StmtKind::VarDecl { ty: Some(ty), .. } => Some(ty.clone()),
        _ => None,
    };
    assert_eq!(annotation(&stmts[0]), Some(*ident("StringLiteral")));
    assert_eq!(annotation(&stmts[1]), Some(parse_expr("StringLiteral[v]")));
}

#[test]
fn rejects_type_parameter_without_a_bound() {
    // Mojo has no unconstrained type parameters, so `[T]` is a parse error.
    let mut parser = Parser::new(Lexer::new("def f[T](x: T) -> T:\n    return x\n"));
    assert!(parser.parse_program().is_err());
}

// --- Traits (Phase 1b) ---

#[test]
fn parses_trait_with_method_requirements() {
    let stmts = parse(
        "trait Quackable:\n    def quack(self) -> String:\n        ...\n    def volume(self, loud: Bool) -> Int:\n        ...\n",
    );
    assert_eq!(
        stmts[0],
        Stmt::from(StmtKind::Trait {
            name: "Quackable".into(),
            refines: vec![],
            methods: vec![
                TraitMethod {
                    ret_reference: None,
                    where_clauses: Vec::new(),
                    accesses: None,
                    decorators: Vec::new(),
                    type_params: vec![],
                    name: "quack".into(),
                    self_convention: None,
                    self_origin: None,
                    self_type: None,
                    params: vec![],
                    positional_only: None,
                    keyword_only: None,
                    raises: false,
                    raises_type: None,
                    ret: Some(*ident("String")),
                    default_body: None,
                },
                TraitMethod {
                    ret_reference: None,
                    where_clauses: Vec::new(),
                    accesses: None,
                    decorators: Vec::new(),
                    type_params: vec![],
                    name: "volume".into(),
                    self_convention: None,
                    self_origin: None,
                    self_type: None,
                    params: vec![fnparam("loud", "Bool")],
                    positional_only: None,
                    keyword_only: None,
                    raises: false,
                    raises_type: None,
                    ret: Some(*ident("Int")),
                    default_body: None,
                },
            ],
            comptime_members: vec![],
        })
    );
}

#[test]
fn parses_single_line_trait_method_requirement() {
    let stmts = parse("trait Animal:\n    def make_sound(self): ...\n");
    match &stmts[0].kind {
        StmtKind::Trait { methods, .. } => {
            assert_eq!(methods.len(), 1);
            assert_eq!(methods[0].name, "make_sound");
            assert_eq!(methods[0].default_body, None);
        }
        other => panic!("expected a trait, got {other:?}"),
    }
}

#[test]
fn parses_decorated_trait_methods() {
    let stmts = parse(
        "trait Tr:\n    @always_inline(\"nodebug\")\n    def m(self) -> Int:\n        return 1\n\
         \n    @no_inline\n    def n(self): ...\n",
    );
    match &stmts[0].kind {
        StmtKind::Trait { methods, .. } => {
            let paths: Vec<_> = methods
                .iter()
                .map(|method| method.decorators[0].path.join("."))
                .collect();
            assert_eq!(paths, ["always_inline", "no_inline"]);
            assert_eq!(methods[0].decorators[0].args.len(), 1);
        }
        other => panic!("expected a trait, got {other:?}"),
    }
    let mut parser = Parser::new(Lexer::new(
        "trait Tr:\n    @always_inline\n    comptime n: Int\n",
    ));
    assert!(parser.parse_program().is_err());
}

#[test]
fn parses_raises_effect_on_trait_requirements() {
    let stmts = parse("trait Fallible:\n    def run(self) raises ValidationError -> Int: ...\n");
    let StmtKind::Trait { methods, .. } = &stmts[0].kind else {
        panic!("expected a trait");
    };
    assert!(methods[0].raises);
    assert_eq!(methods[0].raises_type, Some(*ident("ValidationError")));
}

#[test]
fn parses_single_line_pass_suite() {
    let stmts = parse("def noop(): pass\n");
    match &stmts[0].kind {
        StmtKind::Def { body, .. } => {
            assert_eq!(body, &vec![Stmt::from(StmtKind::Pass)]);
        }
        other => panic!("expected a def, got {other:?}"),
    }
}

#[test]
fn parses_placeholder_and_semicolon_function_styles() {
    let stmts = parse(concat!(
        "def func1(r: Int): ...\n",
        "def func2(): pass\n",
        "def func3(): print(\"Hello World!\"); print(\"Good bye!\")\n",
        "def func4():\n",
        "    pass\n",
        "def main(): func3()\n",
    ));
    assert_eq!(stmts.len(), 5);
    match &stmts[0].kind {
        StmtKind::Def { body, .. } => assert_eq!(body, &vec![Stmt::from(StmtKind::Pass)]),
        other => panic!("expected a def, got {other:?}"),
    }
    match &stmts[2].kind {
        StmtKind::Def { body, .. } => assert_eq!(body.len(), 2),
        other => panic!("expected a def, got {other:?}"),
    }
    match &stmts[4].kind {
        StmtKind::Def { body, .. } => assert_eq!(body.len(), 1),
        other => panic!("expected a def, got {other:?}"),
    }
}

#[test]
fn parses_trait_receiver_conventions() {
    let stmts = parse(
        "trait Receivers:\n    def read_it(self):\n        ...\n    def mutate(mut self):\n        ...\n    def consume(var self):\n        ...\n    def borrow(ref self):\n        ...\n",
    );
    match &stmts[0].kind {
        StmtKind::Trait { methods, .. } => {
            assert_eq!(methods[0].self_convention, None);
            assert_eq!(methods[1].self_convention, Some(ArgConvention::Mut));
            assert_eq!(methods[2].self_convention, Some(ArgConvention::Var));
            assert_eq!(methods[3].self_convention, Some(ArgConvention::Ref));
        }
        other => panic!("expected a trait, got {other:?}"),
    }
}

#[test]
fn parses_struct_conformance_list() {
    let stmts = parse("@fieldwise_init\nstruct Duck(Copyable, Quackable):\n    var name: String\n");
    match &stmts[0].kind {
        StmtKind::Struct { conforms, .. } => {
            assert_eq!(names(conforms), ["Copyable", "Quackable"]);
        }
        other => panic!("expected a struct, got {other:?}"),
    }
}

#[test]
fn parses_a_method_value_parameter_typed_by_self_param() {
    let statements = parse(
        "struct S[T: AnyType]:\n    def pick[v: Self.T](self) -> Self.T:\n        return v\n",
    );
    let StmtKind::Struct { methods, .. } = &statements[0].kind else {
        panic!("expected struct");
    };
    let parameter = &methods[0].type_params[0];
    assert_eq!(parameter.name, "v");
    assert_eq!(parameter.spelled_head().as_deref(), Some("Self.T"));
    assert_eq!(parameter.value_type, Some(parse_expr("Self.T")));
}

#[test]
fn parses_value_parameters_typed_by_qualified_types() {
    let statements = parse("def h[t: AnyType, //, x: M.A, raw: M.L[t]]():\n    pass\n");
    let StmtKind::Def { type_params, .. } = &statements[0].kind else {
        panic!("expected def");
    };
    assert_eq!(type_params[1].value_type, Some(parse_expr("M.A")));
    assert_eq!(
        type_params[2].value_type,
        Some(Expr::from(ExprKind::Index {
            object: bx(ExprKind::Member {
                object: ident("M"),
                field: "L".into(),
            }),
            index: ident("t"),
        }))
    );
}

#[test]
fn parses_a_member_application_in_type_position() {
    let statements = parse(
        "def f[raw: _MLIR.KGENParamListType[Int]](x: S[Int].Of[Bool], y: M.Buf[3]):\n    \
         var z: M.Of[Int]()[0] = 4\n",
    );
    let StmtKind::Def {
        type_params,
        params,
        body,
        ..
    } = &statements[0].kind
    else {
        panic!("expected def");
    };
    // A member's one bracket operand is a subscript operand the checker
    // classifies, a type (`Int`) or a value (`3`) alike.
    assert_eq!(
        type_params[0].value_type,
        Some(parse_expr("_MLIR.KGENParamListType[Int]"))
    );
    assert_eq!(params[0].ty, parse_expr("S[Int].Of[Bool]"));
    assert_eq!(params[1].ty, parse_expr("M.Buf[3]"));
    let StmtKind::VarDecl { ty: Some(ty), .. } = &body[0].kind else {
        panic!("expected a var declaration");
    };
    assert!(matches!(&ty.kind, ExprKind::Index { object, index }
        if **index == int_expr(0)
            && matches!(&object.kind, ExprKind::Invoke { callee, param_args, args, .. }
                if args.is_empty()
                    && param_args == &[ParamArg::Value(*ident("Int"))]
                    && matches!(&callee.kind, ExprKind::Member { field, .. } if field == "Of"))));
}

#[test]
fn a_bracket_list_after_a_projection_that_is_no_member_is_its_expression() {
    let statements = parse("def f(x: Self.Ts[1, 2]):\n    pass\n");
    let StmtKind::Def { params, .. } = &statements[0].kind else {
        panic!("expected a def");
    };
    assert_eq!(params[0].ty, parse_expr("Self.Ts[1, 2]"));
    assert!(
        matches!(params[0].ty.kind, ExprKind::MultiIndex { .. }),
        "{:?}",
        params[0].ty
    );
}

#[test]
fn parses_a_member_application_in_expression_position_as_a_subscript() {
    let member = |object: ExprKind, field: &str| {
        bx(ExprKind::Member {
            object: bx(object),
            field: field.into(),
        })
    };
    assert_eq!(
        parse_expr("S[Int].Of[Bool]\n").kind,
        ExprKind::Index {
            object: member(
                ExprKind::Index {
                    object: bx(ExprKind::Identifier("S".into())),
                    index: bx(ExprKind::Identifier("Int".into())),
                },
                "Of",
            ),
            index: bx(ExprKind::Identifier("Bool".into())),
        }
    );
    assert_eq!(
        parse_expr("P.two[1, b=2]\n").kind,
        ExprKind::MultiIndex {
            object: member(ExprKind::Identifier("P".into()), "two"),
            args: vec![
                SubscriptArg::Index(*int(1)),
                SubscriptArg::Keyword {
                    name: "b".into(),
                    value: *int(2),
                },
            ],
        }
    );
    // A value-rooted member's bracket is the same subscript node: sema,
    // not the parser, rejects a method's specialization as a value.
    assert_eq!(
        parse_expr("x.f[Int]\n").kind,
        ExprKind::Index {
            object: member(ExprKind::Identifier("x".into()), "f"),
            index: bx(ExprKind::Identifier("Int".into())),
        }
    );
}

#[test]
fn parses_a_subscript_of_a_construction_as_a_type_projection() {
    let statements = parse(
        "def f[*Ts: AnyType](ref x: TypeList[Ts.values]()[1]) -> ref[x] TypeList[Ts.values]()[1]:\n    \
         var y: TypeList[Ts.values]()[1] = x\n    \
         return rebind[TypeList[Ts.values]()[1]](y)\n",
    );
    let StmtKind::Def {
        params,
        ret,
        ret_reference,
        body,
        ..
    } = &statements[0].kind
    else {
        panic!("expected def");
    };
    let is_construction = |value: &Expr| {
        matches!(&value.kind, ExprKind::Call { name, param_args, args, .. }
            if name == "TypeList" && param_args.len() == 1 && args.is_empty())
    };
    let is_projection =
        |ty: &Expr| matches!(&ty.kind, ExprKind::Index { object, .. } if is_construction(object));
    assert!(is_projection(&params[0].ty));
    assert!(ret_reference.is_some());
    assert!(ret.as_ref().is_some_and(is_projection));
    let StmtKind::VarDecl { ty: Some(ty), .. } = &body[0].kind else {
        panic!("expected a var declaration");
    };
    assert!(is_projection(ty));
    let StmtKind::Return(Some(value)) = &body[1].kind else {
        panic!("expected a return");
    };
    let ExprKind::Call { param_args, .. } = &value.kind else {
        panic!("expected a rebind call");
    };
    assert!(matches!(param_args.as_slice(), [ParamArg::Value(Expr {
        kind: ExprKind::Index { object, .. },
        ..
    })] if is_construction(object)));
}

#[test]
fn parses_trait_valued_parameters_spelled_type_of() {
    let statements = parse(
        "struct Box[Tr: type_of(Copyable & Hashable), //, n: Int]:\n    pass\n\
         def g[Tr: type_of(AnyType) = Copyable]():\n    var y: type_of(x) = 3\n",
    );
    let StmtKind::Struct { type_params, .. } = &statements[0].kind else {
        panic!("expected struct");
    };
    assert_eq!(type_params[0].spelled_head().as_deref(), Some("type_of"));
    assert!(type_params[0].infer_only);
    assert_eq!(
        type_params[0].value_type,
        Some(parse_expr("type_of(Copyable & Hashable)"))
    );
    assert_eq!(type_params[1].bound_names().collect::<Vec<_>>(), ["Int"]);
    let StmtKind::Def {
        type_params, body, ..
    } = &statements[1].kind
    else {
        panic!("expected def");
    };
    assert_eq!(
        type_params[0].value_type,
        Some(parse_expr("type_of(AnyType)"))
    );
    assert!(type_params[0].default.is_some());
    let StmtKind::VarDecl { ty, .. } = &body[0].kind else {
        panic!("expected a var declaration");
    };
    assert_eq!(ty, &Some(parse_expr("type_of(x)")));
}

#[test]
fn parses_generator_types_as_parameter_types_and_alias_bodies() {
    let statements = parse(
        "comptime Gen = __generator_type[Idx: Int] Int\n\
         def apply[G: __generator_type[T: AnyType, U: AnyType] T, H: __generator_type Int]():\n    pass\n",
    );
    let StmtKind::Comptime { value, .. } = &statements[0].kind else {
        panic!("expected a comptime alias");
    };
    let (params, result) = generator_type(value);
    assert_eq!(params[0].name, "Idx");
    assert_eq!(result, *ident("Int"));
    let StmtKind::Def { type_params, .. } = &statements[1].kind else {
        panic!("expected def");
    };
    assert_eq!(
        type_params[0].spelled_head().as_deref(),
        Some("__generator_type")
    );
    let (params, result) = generator_type(type_params[0].value_type.as_ref().unwrap());
    assert_eq!(params.len(), 2);
    assert_eq!(result, *ident("T"));
    let (params, result) = generator_type(type_params[1].value_type.as_ref().unwrap());
    assert_eq!(params, [] as [mojito::TypeParam; 0]);
    assert_eq!(result, *ident("Int"));
}

#[test]
fn parses_a_trait_composition_as_a_generator_types_result() {
    let statements = parse(
        "def make[G: __generator_type[T: Copyable] Copyable & Defaultable, n: Int]():\n    pass\n",
    );
    let StmtKind::Def { type_params, .. } = &statements[0].kind else {
        panic!("expected def");
    };
    assert_eq!(type_params.len(), 2);
    assert_eq!(
        type_params[0].spelled_head().as_deref(),
        Some("__generator_type")
    );
    let (_, result) = generator_type(type_params[0].value_type.as_ref().unwrap());
    assert_eq!(result, parse_expr("Copyable & Defaultable"));
}

#[test]
fn rejects_a_generator_type_without_a_result() {
    let mut parser = Parser::new(Lexer::new(
        "def apply[G: __generator_type[Idx: Int]]():\n    pass\n",
    ));
    let error = parser
        .parse_program()
        .expect_err("a missing generator result");
    assert!(
        error.to_string().contains("Expected an expression"),
        "{error}"
    );
}

#[test]
fn parses_the_comptime_interpreter_query_as_a_keyword_expression() {
    let statements = parse("def f() -> Bool:\n    return __is_run_in_comptime_interpreter\n");
    let StmtKind::Def { body, .. } = &statements[0].kind else {
        panic!("expected def");
    };
    let StmtKind::Return(Some(value)) = &body[0].kind else {
        panic!("expected a return");
    };
    assert_eq!(value.kind, ExprKind::IsRunInComptimeInterpreter);
}

#[test]
fn rejects_the_comptime_interpreter_query_as_a_function_name() {
    let mut parser = Parser::new(Lexer::new(
        "def __is_run_in_comptime_interpreter():\n    pass\n",
    ));
    assert!(parser.parse_program().is_err());
}

#[test]
fn parses_a_bare_type_of_bound_as_a_bound_name() {
    let statements = parse("def g[T: type_of]():\n    pass\n");
    let StmtKind::Def { type_params, .. } = &statements[0].kind else {
        panic!("expected def");
    };
    assert_eq!(
        type_params[0].bound_names().collect::<Vec<_>>(),
        ["type_of"]
    );
    assert_eq!(type_params[0].value_type, None);
}

#[test]
fn retains_conditional_struct_conformance_predicates() {
    let statements =
        parse("struct Wrapper[T: AnyType](Writable where conforms_to(T, Writable)):\n    pass\n");
    let StmtKind::Struct {
        conforms,
        conformance_conditions,
        ..
    } = &statements[0].kind
    else {
        panic!("expected struct");
    };
    assert_eq!(names(conforms), ["Writable"]);
    assert_eq!(conformance_conditions.len(), 1);
    assert_eq!(conformance_conditions[0].0.identifier(), Some("Writable"));
}

#[test]
fn reads_not_conformance_as_never_condition() {
    let statements =
        parse("struct S(Other, not Movable, not Deinitable else \"call close()\"):\n    pass\n");
    let StmtKind::Struct {
        conforms,
        conformance_conditions,
        ..
    } = &statements[0].kind
    else {
        panic!("expected struct");
    };
    assert_eq!(names(conforms), ["Other", "Movable", "Deinitable"]);
    assert_eq!(conformance_conditions.len(), 2);
    assert_eq!(conformance_conditions[0].0.identifier(), Some("Movable"));
    assert!(conformance_conditions[0].1.is_never_condition());
    assert_eq!(conformance_conditions[0].1.never_condition_reason(), None);
    assert_eq!(conformance_conditions[1].0.identifier(), Some("Deinitable"));
    assert_eq!(
        conformance_conditions[1].1.never_condition_reason(),
        Some("call close()")
    );
}

#[test]
fn records_each_not_conformance_entry_span() {
    let source = "struct S(A & B, not B, not (A & C) else \"why\", B where False):\n    pass\n";
    let statements = parse(source);
    let StmtKind::Struct {
        conformance_opt_outs,
        ..
    } = &statements[0].kind
    else {
        panic!("expected struct");
    };
    let spelled: Vec<_> = conformance_opt_outs
        .iter()
        .map(|&(start, end)| &source[start..end])
        .collect();
    assert_eq!(spelled, ["not B", "not (A & C) else \"why\""]);
}

#[test]
fn reads_composition_conformance_entries_per_trait() {
    let statements = parse(
        "struct S[T: AnyType](A & (B & C) where conforms_to(T, A), not D & E else \"why\"):\n    pass\ntrait F(A & B):\n    pass\n",
    );
    let StmtKind::Struct {
        conforms,
        conformance_conditions,
        ..
    } = &statements[0].kind
    else {
        panic!("expected struct");
    };
    assert_eq!(names(conforms), ["A", "B", "C", "D", "E"]);
    let conditioned: Vec<_> = conformance_conditions
        .iter()
        .filter_map(|(entry, _)| entry.identifier())
        .collect();
    assert_eq!(conditioned, ["A", "B", "C", "D", "E"]);
    assert!(!conformance_conditions[2].1.is_never_condition());
    assert_eq!(
        conformance_conditions[4].1.never_condition_reason(),
        Some("why")
    );
    let StmtKind::Trait { refines, .. } = &statements[1].kind else {
        panic!("expected trait");
    };
    assert_eq!(names(refines), ["A", "B"]);
}

#[test]
fn keeps_module_qualified_conformance_entries_as_expressions() {
    let statements = parse(
        "struct S(m.Greet & Copyable, not m.Other):\n    pass\ntrait H(m.Greet):\n    pass\n",
    );
    let qualified = |entry: &Expr, trait_name: &str| {
        matches!(&entry.kind, ExprKind::Member { object, field }
            if field == trait_name && object.identifier() == Some("m"))
    };
    let StmtKind::Struct {
        conforms,
        conformance_conditions,
        ..
    } = &statements[0].kind
    else {
        panic!("expected struct");
    };
    assert_eq!(conforms.len(), 3);
    assert!(qualified(&conforms[0], "Greet"));
    assert_eq!(conforms[1].identifier(), Some("Copyable"));
    assert!(qualified(&conforms[2], "Other"));
    assert!(qualified(&conformance_conditions[0].0, "Other"));
    let StmtKind::Trait { refines, .. } = &statements[1].kind else {
        panic!("expected trait");
    };
    assert!(matches!(refines.as_slice(), [entry] if qualified(entry, "Greet")));
}

#[test]
fn rejects_not_conformance_without_trait_name() {
    for source in [
        "struct S(not):\n    pass\n",
        "struct S(not Movable else 1):\n    pass\n",
        "struct S(not (A &)):\n    pass\n",
    ] {
        let mut parser = Parser::new(Lexer::new(source));
        assert!(parser.parse_program().is_err(), "{source:?} parsed");
    }
}

#[test]
fn parses_bare_self_type_in_trait_method() {
    // `other: Self` — the `Self` type in a trait requirement.
    let stmts = parse("trait Eq2:\n    def same(self, other: Self) -> Bool:\n        ...\n");
    match &stmts[0].kind {
        StmtKind::Trait { methods, .. } => {
            assert_eq!(methods[0].params[0].ty, *ident("Self"));
        }
        other => panic!("expected a trait, got {other:?}"),
    }
}

#[test]
fn parses_trait_default_method_body() {
    // A real method body parses as a default implementation (was a parse error);
    // the checker flags it — see the checker/asset tests.
    match &parse("trait Q:\n    def q(self) -> Int:\n        return 1\n")[0].kind {
        StmtKind::Trait { methods, .. } => {
            assert_eq!(
                methods[0].default_body,
                Some(vec![Stmt::from(StmtKind::Return(Some(Expr::from(
                    ExprKind::Int(1i64.into())
                ))))])
            );
        }
        other => panic!("expected a trait, got {other:?}"),
    }
}

#[test]
fn parses_documented_trait_requirement() {
    // A docstring before `...` documents a requirement; before statements it
    // begins a default body.
    let source = "trait Q:\n    def q(self) -> Int:\n        \"\"\"Doc.\"\"\"\n        ...\n\n    def r(self) -> Int:\n        \"\"\"Doc.\"\"\"\n        return 1\n";
    match &parse(source)[0].kind {
        StmtKind::Trait { methods, .. } => {
            assert_eq!(methods[0].default_body, None);
            assert_eq!(
                methods[1].default_body,
                Some(vec![Stmt::from(StmtKind::Return(Some(Expr::from(
                    ExprKind::Int(1i64.into())
                ))))])
            );
        }
        other => panic!("expected a trait, got {other:?}"),
    }
}

#[test]
fn parses_trait_inheritance_list() {
    // `trait Bird(Animal, Named):` — the refinement (super-trait) list.
    match &parse("trait Bird(Animal, Named):\n    def fly(self):\n        ...\n")[0].kind {
        StmtKind::Trait {
            refines, methods, ..
        } => {
            assert_eq!(names(refines), ["Animal", "Named"]);
            assert_eq!(methods[0].default_body, None); // `...` is a pure requirement
        }
        other => panic!("expected a trait, got {other:?}"),
    }
}

#[test]
fn parses_pass_in_trait_body() {
    // `pass` declares nothing: a refining trait may add no member.
    match &parse("trait Measured(Sized):\n    pass\n")[0].kind {
        StmtKind::Trait {
            refines,
            methods,
            comptime_members,
            ..
        } => {
            assert_eq!(names(refines), ["Sized"]);
            assert!(methods.is_empty() && comptime_members.is_empty());
        }
        other => panic!("expected a trait, got {other:?}"),
    }
}

#[test]
fn a_trait_comptime_member_composition_is_one_expression() {
    let StmtKind::Trait {
        comptime_members, ..
    } = &parse("trait Holder:\n    comptime Element: Copyable & Defaultable\n")[0].kind
    else {
        panic!("expected a trait");
    };
    assert_eq!(
        comptime_members[0].ty,
        Expr::from(ExprKind::Infix(
            InfixOp::BitAnd,
            ident("Copyable"),
            ident("Defaultable"),
        ))
    );
}

#[test]
fn parses_trait_comptime_member() {
    // `comptime count: Int` — a compile-time member requirement.
    match &parse("trait Repeater:\n    comptime count: Int\n")[0].kind {
        StmtKind::Trait {
            comptime_members, ..
        } => {
            assert_eq!(
                comptime_members,
                &vec![TraitComptime {
                    name: "count".into(),
                    params: vec![],
                    ty: *ident("Int"),
                    where_clauses: Vec::new(),
                    default: None,
                }]
            );
        }
        other => panic!("expected a trait, got {other:?}"),
    }
}

#[test]
fn parses_trait_comptime_member_default() {
    // `comptime count: Int = 3` — a requirement a conformer may omit.
    match &parse("trait Repeater:\n    comptime count: Int = 3\n")[0].kind {
        StmtKind::Trait {
            comptime_members, ..
        } => {
            assert_eq!(comptime_members.len(), 1);
            assert!(matches!(
                comptime_members[0]
                    .default
                    .as_ref()
                    .map(|value| &value.kind),
                Some(ExprKind::Int(_))
            ));
        }
        other => panic!("expected a trait, got {other:?}"),
    }
}

#[test]
fn parses_associated_type_annotation() {
    match &parse("def first[C: Iterable](c: C) -> C.Element:\n    pass\n")[0].kind {
        StmtKind::Def { ret, .. } => {
            assert_eq!(
                ret,
                &Some(Expr::from(ExprKind::Member {
                    object: ident("C"),
                    field: "Element".into(),
                }))
            );
        }
        other => panic!("expected a def, got {other:?}"),
    }
}

#[test]
fn parses_dependent_indexed_type_projection_structurally() {
    let program = parse(
        "def outer():\n    var values = (1, True)\n    def visit[index: Int](value: values.Ts[index + 1]):\n        pass\n",
    );
    let StmtKind::Def { body, .. } = &program[0].kind else {
        panic!("expected outer def");
    };
    let StmtKind::Def { params, .. } = &body[1].kind else {
        panic!("expected nested def");
    };
    assert_eq!(
        params[0].ty,
        Expr::from(ExprKind::Index {
            object: bx(ExprKind::Member {
                object: ident("values"),
                field: "Ts".into(),
            }),
            index: bx(ExprKind::Infix(InfixOp::Add, ident("index"), int(1))),
        })
    );
}

#[test]
fn parses_struct_comptime_associated_member() {
    match &parse("@fieldwise_init\nstruct Box[T: AnyType]:\n    comptime Element = Self.T\n    var value: Self.T\n")[0].kind {
        StmtKind::Struct {
            associated,
            fields,
            ..
        } => {
            assert_eq!(
                associated,
                &vec![StructComptime {
                    name: "Element".into(),
                    params: vec![],
                    ty: None,
                    where_clauses: Vec::new(),
                    value: Expr::from(ExprKind::Member {
                        object: ident("Self"),
                        field: "T".into(),
                    })
                }]
            );
            assert_eq!(fields[0].name, "value");
        }
        other => panic!("expected a struct, got {other:?}"),
    }
}

// --- Value parameters + comptime (Phase 2) ---

#[test]
fn parses_comptime_constant() {
    let stmts = parse("comptime N = 2 * 4\n");
    assert_eq!(
        stmts[0],
        Stmt::from(StmtKind::Comptime {
            name: "N".into(),
            type_params: vec![],
            ty: None,
            where_clauses: Vec::new(),
            value: Expr::from(ExprKind::Infix(InfixOp::Mul, int(2), int(4))),
        })
    );
}

#[test]
fn parses_annotated_comptime_constant() {
    let stmts = parse("comptime counter: Int = 1\n");
    assert_eq!(
        stmts[0],
        Stmt::from(StmtKind::Comptime {
            name: "counter".into(),
            type_params: vec![],
            ty: Some(*ident("Int")),
            where_clauses: Vec::new(),
            value: int_expr(1),
        })
    );
}

#[test]
fn retains_where_messages_on_struct_and_comptime_declarations() {
    let statements = parse(
        "struct Box[T: AnyType] where (True, \"Box enabled\"):\n    comptime Item[U: AnyType]: AnyType where (True, \"Item enabled\") = U\n\ntrait HasItem:\n    comptime Item: AnyType where (True, \"requirement enabled\")\n\ncomptime Alias[T: AnyType]: AnyType where (True, \"Alias enabled\") = T\n",
    );

    let StmtKind::Struct {
        where_clauses,
        associated,
        ..
    } = &statements[0].kind
    else {
        panic!("expected struct declaration");
    };
    assert_eq!(where_clauses.len(), 1);
    assert_eq!(associated[0].ty, Some(*ident("AnyType")));
    assert_eq!(associated[0].where_clauses.len(), 1);

    let StmtKind::Trait {
        comptime_members, ..
    } = &statements[1].kind
    else {
        panic!("expected trait declaration");
    };
    assert_eq!(comptime_members[0].where_clauses.len(), 1);

    let StmtKind::Comptime {
        type_params,
        ty,
        where_clauses,
        ..
    } = &statements[2].kind
    else {
        panic!("expected comptime declaration");
    };
    assert_eq!(type_params.len(), 1);
    assert_eq!(ty, &Some(*ident("AnyType")));
    assert_eq!(where_clauses.len(), 1);
}

#[test]
fn retains_repeated_where_clauses_independently_on_every_declaration_family() {
    let statements = parse(
        "def f[T: AnyType]() -> Int where (True, \"m1\") where (True, \"m2\"):\n    return 0\n\nstruct Box[T: AnyType] where (True, \"m1\") where (True, \"m2\"):\n    comptime Item[U: AnyType]: AnyType where (True, \"m1\") where (True, \"m2\") = U\n    def get[U: AnyType](self) -> Int where (True, \"m1\") where (True, \"m2\"):\n        return 0\n\ntrait HasItem:\n    comptime Item: AnyType where (True, \"m1\") where (True, \"m2\")\n    def req[U: AnyType](self) -> Int where (True, \"m1\") where (True, \"m2\"):\n        ...\n\ncomptime Alias[T: AnyType]: AnyType where (True, \"m1\") where (True, \"m2\") = T\n",
    );

    let StmtKind::Def { where_clauses, .. } = &statements[0].kind else {
        panic!("expected def declaration");
    };
    assert_eq!(where_clauses.len(), 2);

    let StmtKind::Struct {
        where_clauses,
        associated,
        methods,
        ..
    } = &statements[1].kind
    else {
        panic!("expected struct declaration");
    };
    assert_eq!(where_clauses.len(), 2);
    assert_eq!(associated[0].where_clauses.len(), 2);
    assert_eq!(methods[0].where_clauses.len(), 2);

    let StmtKind::Trait {
        comptime_members,
        methods,
        ..
    } = &statements[2].kind
    else {
        panic!("expected trait declaration");
    };
    assert_eq!(comptime_members[0].where_clauses.len(), 2);
    assert_eq!(methods[0].where_clauses.len(), 2);

    let StmtKind::Comptime { where_clauses, .. } = &statements[3].kind else {
        panic!("expected comptime declaration");
    };
    assert_eq!(where_clauses.len(), 2);
}

#[test]
fn parses_docstrings_in_declaration_positions() {
    let _ = parse(
        "\"\"\"Module docs.\"\"\"\n\nstruct S:\n    \"\"\"Struct docs.\"\"\"\n    var x: Int\n    \"\"\"Field docs.\"\"\"\n    comptime N = 1\n    \"\"\"Constant docs.\"\"\"\n    def get(self) -> Int:\n        \"\"\"Method docs.\"\"\"\n        return self.x\n\ntrait T:\n    \"\"\"Trait docs.\"\"\"\n    def get(self) -> Int:\n        ...\n",
    );
}

#[test]
fn parses_comptime_if_with_else() {
    // `comptime if` mirrors a normal `if` (branches + optional else), and only
    // a function body may contain one.
    let stmts = parse("def f():\n    comptime if N > 4:\n        pass\n    else:\n        pass\n");
    let body = match &stmts[0].kind {
        StmtKind::Def { body, .. } => body,
        other => panic!("expected a def, got {other:?}"),
    };
    match &body[0].kind {
        StmtKind::ComptimeIf { branches, orelse } => {
            assert_eq!(branches.len(), 1);
            assert_eq!(
                branches[0].0,
                Condition::Expr(Expr::from(ExprKind::Infix(InfixOp::Gt, ident("N"), int(4))))
            );
            assert_eq!(branches[0].1, vec![Stmt::from(StmtKind::Pass)]);
            assert_eq!(orelse, &Some(vec![Stmt::from(StmtKind::Pass)]));
        }
        other => panic!("expected a ComptimeIf, got {other:?}"),
    }
}

#[test]
fn parses_comptime_for() {
    assert_eq!(
        parse("comptime for i in range(4):\n    pass\n")[0],
        Stmt::from(StmtKind::ComptimeFor {
            var: "i".into(),
            iter: Expr::from(ExprKind::Call {
                name: "range".into(),
                param_args: vec![],
                args: vec![int_expr(4)],
                kwargs: vec![],
            }),
            body: vec![Stmt::from(StmtKind::Pass)],
        })
    );
}

#[test]
fn parses_value_parameter_header() {
    // `[size: Int]` parses like any other parameter (the checker classifies it).
    let stmts = parse("@fieldwise_init\nstruct FixedBuffer[size: Int]:\n    var tag: Int\n");
    match &stmts[0].kind {
        StmtKind::Struct { type_params, .. } => {
            assert_eq!(
                type_params,
                &vec![TypeParam {
                    value_type: None,
                    name: "size".into(),
                    bounds: vec![*ident("Int")],
                    callable_bound: None,
                    infer_only: false,
                    keyword_only: false,
                    default: None,
                }]
            );
        }
        other => panic!("expected a struct, got {other:?}"),
    }
}

#[test]
fn retains_named_parameter_arguments_and_generic_method_parameters() {
    let statements = parse(
        "struct Factory:\n    def make[T: AnyType](self, value: T) -> T:\n        return value\n\ndef main():\n    var x = Factory.make[kind=Int](1)\n",
    );
    let StmtKind::Struct { methods, .. } = &statements[0].kind else {
        panic!("expected struct");
    };
    assert_eq!(methods[0].type_params.len(), 1);
}

#[test]
fn retains_trailing_where_constraints() {
    let statements = parse("def f[n: Int]() -> Int where n > 0 and n < 10:\n    return n\n");
    let StmtKind::Def { where_clauses, .. } = &statements[0].kind else {
        panic!("expected def");
    };
    assert_eq!(where_clauses.len(), 1);
}

#[test]
fn rejects_removed_parameter_list_where_constraints() {
    assert!(mojito::parse("def f[n: Int where n > 0]():\n    pass\n").is_err());
}

#[test]
fn parses_explicit_value_argument_in_annotation_and_call() {
    // Value argument in an annotation: `FixedBuffer[2 + 3]`.
    let stmts = parse("var b: FixedBuffer[2 + 3] = FixedBuffer[5](0)\n");
    match &stmts[0].kind {
        StmtKind::VarDecl {
            ty: Some(ty),
            value,
            ..
        } => {
            assert_eq!(
                ty,
                &Expr::from(ExprKind::Index {
                    object: ident("FixedBuffer"),
                    index: bx(ExprKind::Infix(InfixOp::Add, int(2), int(3))),
                })
            );
            // Value argument in a construction: `FixedBuffer[5](0)`.
            assert_eq!(
                *value,
                Expr::from(ExprKind::Call {
                    name: "FixedBuffer".into(),
                    param_args: vec![ParamArg::Value(int_expr(5))],
                    args: vec![int_expr(0)],
                    kwargs: vec![],
                })
            );
        }
        other => panic!("expected a var decl, got {other:?}"),
    }
}

// --- Imports (parsed, not resolved) ---

#[test]
fn parses_import_dotted_with_alias() {
    assert_eq!(
        parse("import mypackage.mymodule as mm\n")[0],
        Stmt::from(StmtKind::Import {
            path: vec!["mypackage".into(), "mymodule".into()],
            alias: Some("mm".into())
        })
    );
    assert_eq!(
        parse("import mymodule\n")[0],
        Stmt::from(StmtKind::Import {
            path: vec!["mymodule".into()],
            alias: None
        })
    );
}

#[test]
fn parses_from_import_names_and_aliases() {
    assert_eq!(
        parse("from mypackage.mymodule import a, b as c, d\n")[0],
        Stmt::from(StmtKind::FromImport {
            level: 0,
            path: vec!["mypackage".into(), "mymodule".into()],
            names: ImportNames::Names(vec![
                iname("a", None),
                iname("b", Some("c")),
                iname("d", None),
            ]),
        })
    );
}

#[test]
fn parses_from_import_wildcard() {
    assert_eq!(
        parse("from mymodule import *\n")[0],
        Stmt::from(StmtKind::FromImport {
            level: 0,
            path: vec!["mymodule".into()],
            names: ImportNames::Wildcard
        })
    );
}

#[test]
fn parses_relative_imports() {
    // One dot before a module.
    assert_eq!(
        parse("from .mymodule import X\n")[0],
        Stmt::from(StmtKind::FromImport {
            level: 1,
            path: vec!["mymodule".into()],
            names: ImportNames::Names(vec![iname("X", None)])
        })
    );
    // Dots only (`from . import X`).
    assert_eq!(
        parse("from . import X\n")[0],
        Stmt::from(StmtKind::FromImport {
            level: 1,
            path: vec![],
            names: ImportNames::Names(vec![iname("X", None)])
        })
    );
    // Two dots.
    assert_eq!(
        parse("from ..pkg import X\n")[0],
        Stmt::from(StmtKind::FromImport {
            level: 2,
            path: vec!["pkg".into()],
            names: ImportNames::Names(vec![iname("X", None)])
        })
    );
    // Three dots come through as a single ellipsis token.
    assert_eq!(
        parse("from ...pkg import X\n")[0],
        Stmt::from(StmtKind::FromImport {
            level: 3,
            path: vec!["pkg".into()],
            names: ImportNames::Names(vec![iname("X", None)])
        })
    );
}

#[test]
fn rejects_from_without_a_module() {
    let mut parser = Parser::new(Lexer::new("from import X\n"));
    assert!(parser.parse_program().is_err());
}

// --- Exceptions ---

#[test]
fn parses_raise() {
    let stmts = parse("raise Error(\"boom\")\n");
    assert_eq!(
        stmts[0],
        Stmt::from(StmtKind::Raise(Expr::from(ExprKind::Call {
            name: "Error".into(),
            param_args: vec![],
            args: vec![Expr::from(ExprKind::Str("boom".into()))],
            kwargs: vec![],
        })))
    );
}

#[test]
fn parses_try_except_else_finally() {
    let stmts = parse("try:\n    pass\nexcept e:\n    pass\nelse:\n    pass\nfinally:\n    pass\n");
    assert_eq!(
        stmts[0],
        Stmt::from(StmtKind::Try {
            body: vec![Stmt::from(StmtKind::Pass)],
            handlers: vec![except(ExceptHead::Name("e".into()))],
            orelse: Some(vec![Stmt::from(StmtKind::Pass)]),
            finalbody: Some(vec![Stmt::from(StmtKind::Pass)]),
        })
    );
}

/// An `except` clause with header `head` whose body is `pass`.
fn except(head: ExceptHead) -> ExceptClause {
    ExceptClause {
        head,
        body: vec![Stmt::from(StmtKind::Pass)],
        span: (0, 0),
    }
}

#[test]
fn parses_try_typed_except_clauses() {
    let source = "try:\n    pass\nexcept AErr as e:\n    pass\nexcept BErr:\n    pass\nexcept List[Int] as l:\n    pass\nexcept as rest:\n    pass\nexcept:\n    pass\n";
    let typed = |name: &str, binding: &str| ExceptHead::Typed {
        ty: Expr::from(ExprKind::Identifier(name.into())),
        binding: Some(binding.into()),
    };
    let StmtKind::Try { handlers, .. } = &parse(source)[0].kind else {
        panic!("a try statement");
    };
    assert_eq!(handlers.len(), 5);
    assert_eq!(handlers[0], except(typed("AErr", "e")));
    assert_eq!(handlers[1], except(ExceptHead::Name("BErr".into())));
    assert!(matches!(
        &handlers[2].head,
        ExceptHead::Typed { binding: Some(binding), .. } if binding == "l"
    ));
    assert_eq!(
        handlers[3],
        except(ExceptHead::CatchAll(Some("rest".into())))
    );
    assert_eq!(handlers[4], except(ExceptHead::CatchAll(None)));
}

#[test]
fn rejects_malformed_except_heads() {
    // A parenthesized binding, as the pin rejects it.
    assert!(mojito::parse("try:\n    pass\nexcept AErr as (e):\n    pass\n").is_err());
    // A non-name head without `as`.
    assert!(mojito::parse("try:\n    pass\nexcept List[Int]:\n    pass\n").is_err());
    // The pin's deprecated `__as` spelling.
    assert!(mojito::parse("try:\n    pass\nexcept AErr __as e:\n    pass\n").is_err());
}

#[test]
fn parses_try_with_only_finally_and_bare_except() {
    // A bare `except:` (no name) and finally-only forms.
    assert_eq!(
        parse("try:\n    pass\nfinally:\n    pass\n")[0],
        Stmt::from(StmtKind::Try {
            body: vec![Stmt::from(StmtKind::Pass)],
            handlers: Vec::new(),
            orelse: None,
            finalbody: Some(vec![Stmt::from(StmtKind::Pass)])
        })
    );
    assert_eq!(
        parse("try:\n    pass\nexcept:\n    pass\n")[0],
        Stmt::from(StmtKind::Try {
            body: vec![Stmt::from(StmtKind::Pass)],
            handlers: vec![except(ExceptHead::CatchAll(None))],
            orelse: None,
            finalbody: None
        })
    );
}

// --- With statements (context managers) ---

#[test]
fn parses_with_single_item_and_binding() {
    assert_eq!(
        parse("with open(p) as f:\n    pass\n")[0],
        Stmt::from(StmtKind::With {
            items: vec![WithItem {
                context: Expr::from(ExprKind::Call {
                    name: "open".into(),
                    param_args: vec![],
                    args: vec![Expr::from(ExprKind::Identifier("p".into()))],
                    kwargs: vec![],
                }),
                var: Some("f".into()),
            }],
            body: vec![Stmt::from(StmtKind::Pass)],
        })
    );
}

#[test]
fn parses_with_multiple_items_and_optional_binding() {
    // Comma-separated managers; the `as` binding is optional per item.
    match &parse("with a() as x, lock():\n    pass\n")[0].kind {
        StmtKind::With { items, body } => {
            assert_eq!(items.len(), 2);
            assert_eq!(items[0].var, Some("x".into()));
            assert_eq!(items[1].var, None);
            assert_eq!(body, &vec![Stmt::from(StmtKind::Pass)]);
        }
        other => panic!("expected a With statement, got {other:?}"),
    }
}

#[test]
fn rejects_with_missing_name_after_as() {
    let mut parser = Parser::new(Lexer::new("with open(p) as:\n    pass\n"));
    assert!(parser.parse_program().is_err());
}

#[test]
fn an_accesses_clause_ends_the_signature_of_every_function_declaration() {
    let statements = parse(
        "def f(mut p: P, q: Q) raises __accesses(mut p.a, none q[], imm Self.o,):\n    pass\n\nstruct S:\n    def m(self) -> Int where True __accesses(\"__unsafe_nested_origins_read_none\"):\n        return 0\n\ntrait T:\n    def r(self) __accesses(nested_origins=.read_none): ...\n",
    );
    let StmtKind::Def {
        raises: true,
        raises_type: None,
        accesses: Some(clause),
        ..
    } = &statements[0].kind
    else {
        panic!("expected a raising def with an accesses clause");
    };
    let access = |entry: &AccessEntry| match entry {
        AccessEntry::Origin { access, .. } => Some(*access),
        AccessEntry::Unchecked(_) | AccessEntry::NestedOrigins { .. } => None,
    };
    assert_eq!(
        clause.entries.iter().map(access).collect::<Vec<_>>(),
        [
            Some(AccessKind::Mut),
            Some(AccessKind::None),
            Some(AccessKind::Imm)
        ]
    );
    let StmtKind::Struct { methods, .. } = &statements[1].kind else {
        panic!("expected a struct");
    };
    assert_eq!(methods[0].where_clauses.len(), 1);
    assert!(matches!(
        methods[0].accesses.as_ref().map(|clause| &*clause.entries),
        Some([AccessEntry::Unchecked(UncheckedAccess::ReadNone)])
    ));
    let StmtKind::Trait { methods, .. } = &statements[2].kind else {
        panic!("expected a trait");
    };
    assert!(matches!(
        methods[0].accesses.as_ref().map(|clause| &*clause.entries),
        Some([AccessEntry::NestedOrigins { .. }])
    ));
}

#[test]
fn a_malformed_accesses_clause_names_what_the_pin_expects() {
    let rejection = |source: &str| {
        Parser::new(Lexer::new(source))
            .parse_program()
            .expect_err(source)
            .to_string()
    };
    for (clause, expected) in [
        ("__accesses", "expected '(' after '__accesses'"),
        (
            "__accesses()",
            "'__accesses' requires at least one access specifier",
        ),
        (
            "__accesses(read x)",
            "expected 'none', 'imm', 'mut', or 'nested_origins' access specifier",
        ),
        (
            "__accesses(imm x y)",
            "expected ',' or ')' after access specifier",
        ),
        (
            "__accesses(nested_origins)",
            "expected '=' after 'nested_origins'",
        ),
        (
            "__accesses(nested_origins=a, nested_origins=b)",
            "nested-origin access mode was already specified",
        ),
        (
            "__accesses(imm x) __accesses(imm x)",
            "'__accesses' clause was already specified",
        ),
        (
            "__accesses(\"foo\")",
            "unsupported experimental access set \"foo\"",
        ),
    ] {
        let error = rejection(&format!("def f(mut x: Int) {clause}: pass\n"));
        assert!(error.contains(expected), "{clause}: {error}");
    }
    let error = rejection("def f(g: def(mut x: Int) thin __accesses(imm x)): pass\n");
    assert!(error.contains("not supported yet"), "{error}");
}

#[test]
fn bare_raises_before_where_clauses_takes_no_error_type() {
    // A contextual `where` after a bare `raises` starts the constraint
    // clauses; it must not be consumed as the raises error type.
    match &parse("def f(x: Int) raises where conforms_to(Int, Copyable):\n    return x\n")[0].kind {
        StmtKind::Def {
            raises,
            raises_type,
            where_clauses,
            ..
        } => {
            assert!(*raises);
            assert_eq!(raises_type, &None);
            assert_eq!(where_clauses.len(), 1);
        }
        other => panic!("expected a def, got {other:?}"),
    }
}

#[test]
fn parses_raises_effect_on_def() {
    // Both the effect and its optional typed error are retained.
    match &parse("def f(x: Int) raises ValidationError -> Int:\n    return x\n")[0].kind {
        StmtKind::Def {
            raises,
            raises_type,
            ..
        } => {
            assert!(*raises);
            assert_eq!(raises_type, &Some(*ident("ValidationError")));
        }
        other => panic!("expected a def, got {other:?}"),
    }
    match &parse("def g(x: Int) -> Int:\n    return x\n")[0].kind {
        StmtKind::Def { raises, .. } => assert!(!*raises),
        other => panic!("expected a def, got {other:?}"),
    }
}

#[test]
fn parses_thin_and_raises_in_either_effect_order() {
    for source in [
        "def first() thin raises -> Int:\n    raise Error(\"boom\")\n",
        "def second() raises thin -> Int:\n    raise Error(\"boom\")\n",
    ] {
        assert!(matches!(
            &parse(source)[0].kind,
            StmtKind::Def { raises: true, .. }
        ));
    }
    assert!(matches!(
        var_function_type("var callback: def() raises thin -> Int = first\n"),
        FunctionTypeExpr {
            raises: true,
            thin: true,
            ..
        }
    ));
}

/// The pin removed the `capturing` effect: every place that spelled it
/// rejects with the pin's text.
#[test]
fn rejects_the_removed_capturing_effect() {
    for source in [
        "def first() capturing raises -> Int:\n    raise Error(\"boom\")\n",
        "def second() raises capturing -> Int:\n    raise Error(\"boom\")\n",
        "struct Callable:\n    def __call__(self) capturing -> Int:\n        return 1\n",
        "trait Callable:\n    def __call__(self) capturing -> Int: ...\n",
        "var callback: def() capturing raises -> Int = first\n",
        "comptime Callback = def[width: Int](Int) capturing[_] -> None\n",
        "def invoke[callback: def(Int) capturing[origins]]():\n    pass\n",
        "var f = lambda (x: Int) capturing -> Int: x\n",
    ] {
        let error = mojito::parse(source).expect_err("`capturing` must reject");
        assert!(
            error.to_string().starts_with(
                "the 'capturing' function effect is no longer supported; use a closure \
                 capture list like '{var}' or '{mut x}' instead"
            ),
            "{source}: {error}"
        );
    }
}

/// The pin removed the `@parameter` closure decorators, and
/// `@__copy_capture` / `@__move_capture` with their own text, on a nested
/// `def`, a module `def`, and a method alike.
#[test]
fn rejects_the_removed_closure_decorators() {
    for (source, expected) in [
        (
            "def main():\n    @parameter\n    def f() -> Int:\n        return 1\n",
            "'@parameter' closures are no longer supported; remove the decorator and declare \
             the captures in a capture list like '{var}' or '{mut x}'",
        ),
        (
            "def main():\n    var n = 1\n\n    @__parameter\n    def f[i: Int]() {n}:\n        print(n)\n",
            "'@__parameter' closures are no longer supported; remove the decorator and declare \
             the captures in a capture list like '{var}' or '{mut x}'",
        ),
        (
            "@parameter\ndef f() -> Int:\n    return 1\n",
            "'@parameter' closures are no longer supported",
        ),
        (
            "struct S:\n    @parameter\n    @staticmethod\n    def f() -> Int:\n        return 1\n",
            "'@parameter' closures are no longer supported",
        ),
        (
            "def main():\n    var k = 1\n    @__copy_capture(k)\n    def f() -> Int:\n        return k\n",
            "'@__copy_capture' is no longer supported; list the captures in a capture list like \
             '{var x}' instead",
        ),
        (
            "def main():\n    var k = 1\n    @__move_capture(k)\n    def f() -> Int:\n        return k\n",
            "'@__move_capture' is no longer supported; list the captures in a capture list like \
             '{var x}' instead",
        ),
    ] {
        let error = mojito::parse(source).expect_err("the decorator must reject");
        assert!(error.to_string().starts_with(expected), "{source}: {error}");
    }
}

/// An origin-bearing reference is never a type argument: upstream reads
/// `ref[o]` as an expression and the referent as a stray token.
#[test]
fn reference_type_argument_reports_the_unclosed_argument_list() {
    for source in [
        "struct S[o: Origin[mut=True]]:\n    var values: Tuple[ref[o] Int, ref[o] Int]\n",
        "struct S[o: Origin[mut=True]]:\n    var values: List[ref[o] Int]\n",
    ] {
        let error = mojito::parse(source).expect_err("a `ref` type argument must reject");
        let rendered = error.to_string();
        assert!(
            rendered.contains("expected ']' in call argument list"),
            "{rendered}"
        );
    }
}

#[test]
fn reference_types_outside_type_arguments_still_parse() {
    parse(
        "def apply[o: Origin, f: def(ref[o] Int) -> ref[o] Int](ref[o] x: Int) -> ref[o] Int:\n    return f(x)\n",
    );
}

#[test]
fn parses_current_and_legacy_closure_capture_lists() {
    let program = parse(
        "def outer():\n    var a = 1\n    var b = 2\n    var c = 3\n    var d = 4\n    var e = 5\n    def inner() raises {mut a, b, var c, var d^, ref e, imm}:\n        pass\n",
    );
    let StmtKind::Def { body, .. } = &program[0].kind else {
        panic!("expected outer def");
    };
    let StmtKind::Def {
        captures: Some(captures),
        ..
    } = &body[5].kind
    else {
        panic!("expected nested closure");
    };
    assert_eq!(captures.default, Some(CaptureKind::Imm));
    assert_eq!(
        captures.entries,
        vec![
            Capture {
                name: "a".into(),
                kind: CaptureKind::Mut,
            },
            Capture {
                name: "b".into(),
                kind: CaptureKind::Imm,
            },
            Capture {
                name: "c".into(),
                kind: CaptureKind::Copy,
            },
            Capture {
                name: "d".into(),
                kind: CaptureKind::Move,
            },
            Capture {
                name: "e".into(),
                kind: CaptureKind::Ref,
            },
        ]
    );

    let bare = parse("def outer():\n    var value = 1\n    def inner() {value}:\n        pass\n");
    let StmtKind::Def { body, .. } = &bare[0].kind else {
        panic!("expected outer def");
    };
    let StmtKind::Def {
        captures: Some(captures),
        ..
    } = &body[1].kind
    else {
        panic!("expected nested closure");
    };
    assert_eq!(captures.entries[0].kind, CaptureKind::Imm);
}

#[test]
fn rejects_removed_unified_capture_spelling() {
    let mut parser = Parser::new(Lexer::new(
        "def outer():\n    var value = 1\n    def inner() unified {value}:\n        pass\n",
    ));
    let err = parser
        .parse_program()
        .expect_err("unified must be rejected");
    assert!(
        format!("{err:?}").contains("'unified {...}' capture spelling is not accepted"),
        "unexpected diagnostic: {err:?}"
    );
}

#[test]
fn parses_transfer_sigil() {
    assert_eq!(parse_expr("x^"), Expr::from(ExprKind::Transfer(ident("x"))));
    // `raise e^` — transfer inside a raise.
    assert_eq!(
        parse("raise e^\n")[0],
        Stmt::from(StmtKind::Raise(Expr::from(ExprKind::Transfer(ident("e")))))
    );
}

#[test]
fn rejects_try_without_except_or_finally() {
    let mut parser = Parser::new(Lexer::new("try:\n    pass\nelse:\n    pass\n"));
    assert!(parser.parse_program().is_err());
}

// --- SIMD ---

#[test]
fn parses_simd_type_and_construction() {
    let stmts = parse("var v: SIMD[DType.int32, 4] = SIMD[DType.int32, 4](1, 2, 3, 4)\n");
    match &stmts[0].kind {
        StmtKind::VarDecl {
            ty: Some(ty),
            value,
            ..
        } => {
            assert_eq!(ty, &parse_expr("SIMD[DType.int32, 4]"));
            assert!(matches!(&ty.kind, ExprKind::MultiIndex { object, args }
                if **object == *ident("SIMD") && args.len() == 2));
            match &value.kind {
                ExprKind::Call {
                    name,
                    param_args,
                    args,
                    ..
                } => {
                    assert_eq!(name, "SIMD");
                    assert_eq!(param_args.len(), 2);
                    assert_eq!(args.len(), 4);
                }
                other => panic!("expected a SIMD construction, got {other:?}"),
            }
        }
        other => panic!("expected a var decl, got {other:?}"),
    }
}

#[test]
fn parses_subscript_as_index() {
    // `v[0]` (no following `(`) is a subscript, not a generic call.
    assert_eq!(
        parse_expr("v[0]"),
        Expr::from(ExprKind::Index {
            object: ident("v"),
            index: int(0)
        })
    );
}

#[test]
fn parses_is_and_is_not_as_comparisons() {
    // `x is None` is an identity comparison (dispatching to `__is__`); the
    // two-word `is not` is one operator, never `is (not None)`.
    assert!(matches!(
        parse_expr("x is None").kind,
        ExprKind::Infix(InfixOp::Is, ref left, ref right)
            if matches!(left.kind, ExprKind::Identifier(ref name) if name == "x")
                && matches!(right.kind, ExprKind::None)
    ));
    assert!(matches!(
        parse_expr("x is not None").kind,
        ExprKind::Infix(InfixOp::IsNot, ref left, ref right)
            if matches!(left.kind, ExprKind::Identifier(ref name) if name == "x")
                && matches!(right.kind, ExprKind::None)
    ));
    // `is` sits at comparison precedence: a sum binds tighter on either side.
    assert!(matches!(
        parse_expr("a + 1 is b").kind,
        ExprKind::Infix(InfixOp::Is, ref left, _)
            if matches!(left.kind, ExprKind::Infix(InfixOp::Add, _, _))
    ));
}

#[test]
fn parses_empty_subscript_as_pointer_dereference_marker() {
    // `p[]` is the pointer-dereference subscript: the index child is the
    // dedicated marker, distinct from a source `p[None]` index expression.
    assert!(matches!(
        parse_expr("p[]").kind,
        ExprKind::Index { object, index }
            if matches!(object.kind, ExprKind::Identifier(ref name) if name == "p")
                && matches!(index.kind, ExprKind::EmptySubscript)
    ));
    // `p[None]` is not a dereference either: over a value base the bracket
    // is an ordinary subscript whose index is the `None` value (a
    // `Dict[Optional[T], _]` key), never the marker.
    assert!(matches!(
        parse_expr("p[None]").kind,
        ExprKind::Index { object, index }
            if matches!(object.kind, ExprKind::Identifier(ref name) if name == "p")
                && matches!(index.kind, ExprKind::None)
    ));
    // Over a type name the bracket is the same subscript node: the parser
    // does not split by base, and the checker rejects the `None` value in a
    // type slot, as the pin does.
    assert!(matches!(
        parse_expr("Wrapper[None]").kind,
        ExprKind::Index { index, .. } if matches!(index.kind, ExprKind::None)
    ));
    // The marker composes as an ordinary suffix: deref of an offset call.
    assert!(matches!(
        parse_expr("p.unsafe_offset(1)[]").kind,
        ExprKind::Index { object, index }
            if matches!(object.kind, ExprKind::MethodCall { .. })
                && matches!(index.kind, ExprKind::EmptySubscript)
    ));
}

#[test]
fn origin_specialization_parses_as_the_subscript_runtime_indexing_does() {
    // The parser never classifies a bracket by its operands: an
    // `origin_of(...)` operand is a subscript like any value operand, and
    // the checker binds it when the base denotes a function.
    assert!(matches!(
        parse_expr("borrow[origin_of(value)]").kind,
        ExprKind::Index { object, index }
            if matches!(object.kind, ExprKind::Identifier(ref name) if name == "borrow")
                && matches!(&index.kind, ExprKind::Call { name, args, .. }
                    if name == "origin_of"
                        && matches!(args.as_slice(), [Expr { kind: ExprKind::Identifier(value), .. }] if value == "value"))
    ));

    assert!(matches!(
        parse_expr("values[index]").kind,
        ExprKind::Index { index, .. }
            if matches!(index.kind, ExprKind::Identifier(ref name) if name == "index")
    ));

    assert!(matches!(
        parse_expr("choose[origin_of(left), origin_of(right)]").kind,
        ExprKind::MultiIndex { object, args }
            if matches!(object.kind, ExprKind::Identifier(ref name) if name == "choose")
                && args.len() == 2
                && args.iter().all(|argument| matches!(
                    argument,
                    mojito::ast::SubscriptArg::Index(Expr {
                        kind: ExprKind::Call { name, .. },
                        ..
                    }) if name == "origin_of"
                ))
    ));

    assert!(matches!(
        parse_expr("grid[row, column]").kind,
        ExprKind::MultiIndex { args, .. }
            if matches!(args.as_slice(), [
                mojito::ast::SubscriptArg::Index(Expr {
                    kind: ExprKind::Identifier(row),
                    ..
                }),
                mojito::ast::SubscriptArg::Index(Expr {
                    kind: ExprKind::Identifier(column),
                    ..
                }),
            ] if row == "row" && column == "column")
    ));
}

#[test]
fn parses_nested_type_argument() {
    // A parameterized type as a type argument: `Box[Pair[Int]]`, whose
    // operand is the expression the checker classifies.
    let stmts = parse("var b: Box[Pair[Int]] = q\n");
    match &stmts[0].kind {
        StmtKind::VarDecl { ty: Some(ty), .. } => {
            assert_eq!(
                ty,
                &Expr::from(ExprKind::Index {
                    object: ident("Box"),
                    index: bx(ExprKind::Index {
                        object: ident("Pair"),
                        index: ident("Int"),
                    }),
                })
            );
        }
        other => panic!("expected a var decl, got {other:?}"),
    }
}

// --- List literals ---

#[test]
fn parses_list_literal() {
    assert_eq!(
        parse_expr("[1, 2, 3]"),
        Expr::from(ExprKind::ListLit(vec![
            int_expr(1),
            int_expr(2),
            int_expr(3)
        ]))
    );
}

#[test]
fn parses_empty_list_literal() {
    assert_eq!(parse_expr("[]"), Expr::from(ExprKind::ListLit(vec![])));
}

// --- Membership: in / not in ---

#[test]
fn parses_in_and_not_in() {
    assert_eq!(
        parse_expr("x in xs"),
        Expr::from(ExprKind::Infix(InfixOp::In, ident("x"), ident("xs")))
    );
    assert_eq!(
        parse_expr("x not in xs"),
        Expr::from(ExprKind::Infix(InfixOp::NotIn, ident("x"), ident("xs")))
    );
}

#[test]
fn in_shares_comparison_precedence() {
    // `1 in xs and 2 in ys` == `(1 in xs) and (2 in ys)`
    assert_eq!(
        parse_expr("1 in xs and 2 in ys"),
        Expr::from(ExprKind::Infix(
            InfixOp::And,
            bx(ExprKind::Infix(InfixOp::In, int(1), ident("xs"))),
            bx(ExprKind::Infix(InfixOp::In, int(2), ident("ys"))),
        ))
    );
}

#[test]
fn rejects_not_without_in() {
    let mut parser = Parser::new(Lexer::new("var a: Bool = 1 not xs\n"));
    assert!(parser.parse_program().is_err());
}

// --- Member-write: mut self + place assignment ---

#[test]
fn parses_mut_self_method() {
    let stmts = parse(
        "@fieldwise_init\nstruct C:\n    var n: Int\n\n    def inc(mut self):\n        self.n = self.n + 1\n",
    );
    let StmtKind::Struct { methods, .. } = &stmts[0].kind else {
        panic!("expected a struct")
    };
    assert_eq!(
        methods[0].self_convention,
        Some(ArgConvention::Mut),
        "method should be mut self"
    );
}

#[test]
fn parses_field_and_nested_place_assignment() {
    // `p.x = e` → SetPlace with a Member place.
    match &parse("p.x = 1\n")[0].kind {
        StmtKind::SetPlace { place, .. } => {
            assert_eq!(
                *place,
                Expr::from(ExprKind::Member {
                    object: ident("p"),
                    field: "x".into()
                })
            );
        }
        other => panic!("expected SetPlace, got {other:?}"),
    }
    // `xs[i].y = e` is also a place.
    assert!(matches!(
        &parse("xs[0].y = 1\n")[0].kind,
        StmtKind::SetPlace { .. }
    ));
}

#[test]
fn parses_any_expression_as_assignment_target() {
    // As upstream, the parser takes any expression as a target; the checker
    // rejects one that is not an lvalue.
    assert!(matches!(
        &parse("1 = 2\n")[0].kind,
        StmtKind::SetPlace { place, .. } if matches!(place.kind, ExprKind::Int(_))
    ));
    assert!(matches!(
        &parse("a + b = 1\n")[0].kind,
        StmtKind::SetPlace { place, .. } if matches!(place.kind, ExprKind::Infix(..))
    ));
    assert!(matches!(
        &parse("a + b += 1\n")[0].kind,
        StmtKind::AugAssign { place, .. } if matches!(place.kind, ExprKind::Infix(..))
    ));
    assert!(matches!(
        &parse("w.at[0]() = 5\n")[0].kind,
        StmtKind::SetPlace { place, .. } if matches!(place.kind, ExprKind::Invoke { .. })
    ));
}

#[test]
fn parses_call_as_assignment_target() {
    assert!(matches!(
        &parse("f(x) = 1\n")[0].kind,
        StmtKind::SetPlace {
            place: Expr {
                kind: ExprKind::Call { .. },
                ..
            },
            ..
        }
    ));
    assert!(matches!(
        &parse("p.get() += 1\n")[0].kind,
        StmtKind::AugAssign {
            place: Expr {
                kind: ExprKind::MethodCall { .. },
                ..
            },
            ..
        }
    ));
}

// --- Tuple unpacking and declaration destructuring ---

#[test]
fn parses_tuple_unpacking() {
    // `x, y = point` is a tuple target of two name places.
    assert_eq!(
        parse("x, y = point\n")[0],
        Stmt::from(StmtKind::Destructure {
            target: DestructureTarget::from(DestructureTargetKind::Tuple(vec![
                place("x"),
                place("y"),
            ])),
            value: Expr::from(ExprKind::Identifier("point".into())),
        })
    );
}

#[test]
fn parses_var_tuple_destructuring() {
    // `var left, right = pair` declares every leaf.
    assert_eq!(
        parse("var left, right = pair\n")[0],
        Stmt::from(StmtKind::Destructure {
            target: DestructureTarget::from(DestructureTargetKind::Tuple(vec![
                declare("left", BindingMode::Var),
                declare("right", BindingMode::Var),
            ])),
            value: Expr::from(ExprKind::Identifier("pair".into())),
        })
    );
}

#[test]
fn tuple_unpacking_allows_place_targets() {
    // Each target obeys the assignment-target rule: a NAME or a place.
    assert!(matches!(
        &parse("p.x, xs[0] = t\n")[0].kind,
        StmtKind::Destructure { target, .. }
            if matches!(&target.kind, DestructureTargetKind::Tuple(items)
                if matches!(&items[0].kind, DestructureTargetKind::Place(Expr { kind: ExprKind::Member { .. }, .. }))
                    && matches!(&items[1].kind, DestructureTargetKind::Place(Expr { kind: ExprKind::Index { .. }, .. })))
    ));
}

#[test]
fn tuple_unpacking_allows_a_trailing_comma() {
    // `a, = t` is a one-target tuple (a trailing comma terminates the list).
    assert_eq!(
        parse("a, = t\n")[0],
        Stmt::from(StmtKind::Destructure {
            target: DestructureTarget::from(DestructureTargetKind::Tuple(vec![place("a")])),
            value: Expr::from(ExprKind::Identifier("t".into())),
        })
    );
}

#[test]
fn call_unpacking_target_is_a_destructuring_place() {
    // A call is an assignment target when it returns a mutable reference
    // (the checker's rule), so a comma list holding one is a destructuring
    // target with a call place rather than a parse error.
    assert!(matches!(
        &parse("a, f() = t\n")[0].kind,
        StmtKind::Destructure { target, .. }
            if matches!(&target.kind, DestructureTargetKind::Tuple(items)
                if matches!(&items[1].kind, DestructureTargetKind::Place(Expr { kind: ExprKind::Call { .. }, .. })))
    ));
}

// --- Recursive destructuring targets ---

fn declare(name: &str, mode: BindingMode) -> DestructureTarget {
    DestructureTarget::from(DestructureTargetKind::Declare {
        name: name.into(),
        mode,
    })
}

fn place(name: &str) -> DestructureTarget {
    DestructureTarget::from(DestructureTargetKind::Place(Expr::from(
        ExprKind::Identifier(name.into()),
    )))
}

fn discard() -> DestructureTarget {
    DestructureTarget::from(DestructureTargetKind::Discard)
}

#[test]
fn parses_nested_mixed_destructuring_target() {
    // `(var a, (ref b, _)) = pair`: a leaf declares, writes, or discards.
    assert_eq!(
        parse("(var a, (ref b, _)) = pair\n")[0],
        Stmt::from(StmtKind::Destructure {
            target: DestructureTarget::from(DestructureTargetKind::Tuple(vec![
                declare("a", BindingMode::Var),
                DestructureTarget::from(DestructureTargetKind::Tuple(vec![
                    declare("b", BindingMode::Ref),
                    discard(),
                ])),
            ])),
            value: Expr::from(ExprKind::Identifier("pair".into())),
        })
    );
}

#[test]
fn var_prefix_distributes_to_every_leaf() {
    // `var (x, (y, z)) = e` declares each name; `var (p, q), r = ...` forms
    // a tuple with the trailing name, which the prefix covers too.
    assert_eq!(
        parse("var (x, (y, z)) = e\n")[0],
        Stmt::from(StmtKind::Destructure {
            target: DestructureTarget::from(DestructureTargetKind::Tuple(vec![
                declare("x", BindingMode::Var),
                DestructureTarget::from(DestructureTargetKind::Tuple(vec![
                    declare("y", BindingMode::Var),
                    declare("z", BindingMode::Var),
                ])),
            ])),
            value: Expr::from(ExprKind::Identifier("e".into())),
        })
    );
    assert!(matches!(
        &parse("var (p, q), r = (7, 8), 9\n")[0].kind,
        StmtKind::Destructure { target, .. }
            if matches!(&target.kind, DestructureTargetKind::Tuple(items)
                if items.len() == 2 && items[1] == declare("r", BindingMode::Var))
    ));
}

#[test]
fn parses_sequence_destructuring_targets() {
    // `var [first, *middle, last] = values` and the assignment form
    // `[x, y] = values`; a starred leaf is the slice between the others.
    assert_eq!(
        parse("var [first, *middle, last] = values\n")[0],
        Stmt::from(StmtKind::Destructure {
            target: DestructureTarget::from(DestructureTargetKind::Sequence(vec![
                SequenceTarget::Element(declare("first", BindingMode::Var)),
                SequenceTarget::Star(declare("middle", BindingMode::Var)),
                SequenceTarget::Element(declare("last", BindingMode::Var)),
            ])),
            value: Expr::from(ExprKind::Identifier("values".into())),
        })
    );
    assert_eq!(
        parse("[x, y] = values\n")[0],
        Stmt::from(StmtKind::Destructure {
            target: DestructureTarget::from(DestructureTargetKind::Sequence(vec![
                SequenceTarget::Element(place("x")),
                SequenceTarget::Element(place("y")),
            ])),
            value: Expr::from(ExprKind::Identifier("values".into())),
        })
    );
    // The star's operand is any target, a nested display included.
    assert_eq!(
        parse("var [f, *[g, *h]] = values\n")[0],
        Stmt::from(StmtKind::Destructure {
            target: DestructureTarget::from(DestructureTargetKind::Sequence(vec![
                SequenceTarget::Element(declare("f", BindingMode::Var)),
                SequenceTarget::Star(DestructureTarget::from(DestructureTargetKind::Sequence(
                    vec![
                        SequenceTarget::Element(declare("g", BindingMode::Var)),
                        SequenceTarget::Star(declare("h", BindingMode::Var)),
                    ]
                ))),
            ])),
            value: Expr::from(ExprKind::Identifier("values".into())),
        })
    );
    let mut parser = Parser::new(Lexer::new("[a, *b, *c] = values\n"));
    assert!(parser.parse_program().is_err());
}

#[test]
fn parenthesized_display_statements_stay_expressions() {
    // A leading `(` or `[` is a target only when `=` follows: a grouped
    // expression, a tuple display, and a list method call are expressions.
    assert!(matches!(
        &parse("(a + 1).foo()\n")[0].kind,
        StmtKind::Expr(Expr {
            kind: ExprKind::MethodCall { .. },
            ..
        })
    ));
    assert!(matches!(
        &parse("(a, b)\n")[0].kind,
        StmtKind::Expr(Expr { kind: ExprKind::TupleLit(items), .. }) if items.len() == 2
    ));
    assert!(matches!(
        &parse("[1, 2].append(3)\n")[0].kind,
        StmtKind::Expr(Expr {
            kind: ExprKind::MethodCall { .. },
            ..
        })
    ));
    assert!(matches!(
        &parse("[f(x) for x in xs]\n")[0].kind,
        StmtKind::Expr(Expr {
            kind: ExprKind::Comprehension { .. },
            ..
        })
    ));
    // A declaring leaf without `=` is an error, not a display.
    let mut parser = Parser::new(Lexer::new("(var a, b)\n"));
    assert!(parser.parse_program().is_err());
}

// --- `match` and `case` patterns ---

fn pat(kind: MatchPatternKind) -> MatchPattern {
    MatchPattern::from(kind)
}

fn bind(name: &str) -> MatchPattern {
    pat(MatchPatternKind::Bind {
        name: name.into(),
        mode: BindingMode::Immutable,
    })
}

fn lit(n: i64) -> MatchPattern {
    pat(MatchPatternKind::Literal {
        value: int_expr(n),
        spelling: Some(n.to_string()),
    })
}

fn match_cases(source: &str) -> Vec<mojito::ast::MatchCase> {
    let body = match &parse(source)[0].kind {
        StmtKind::Def { body, .. } => body.clone(),
        other => panic!("expected a def, got {other:?}"),
    };
    match &body[0].kind {
        StmtKind::Match { cases, .. } => cases.clone(),
        other => panic!("expected a match, got {other:?}"),
    }
}

#[test]
fn parses_match_in_both_case_layouts() {
    // Cases may share the `match` indent (Mojo style) or sit one level in
    // (Python style); a case body may be on the `case` line.
    let same_indent =
        match_cases("def f(x: Int):\n    match x:\n    case 0:\n        pass\n    case _: pass\n");
    let indented = match_cases(
        "def f(x: Int):\n    match x:\n        case 0:\n            pass\n\n        case _:\n            pass\n",
    );
    for cases in [&same_indent, &indented] {
        assert_eq!(cases.len(), 2);
        assert_eq!(cases[0].pattern, lit(0));
        assert_eq!(cases[1].pattern, pat(MatchPatternKind::Wildcard));
        assert_eq!(cases[0].body, vec![Stmt::from(StmtKind::Pass)]);
    }
    // A statement after the same-indent cases belongs to the enclosing body.
    let stmts = parse("def f(x: Int):\n    match x:\n    case 0:\n        pass\n    return 1\n");
    let StmtKind::Def { body, .. } = &stmts[0].kind else {
        panic!("expected a def");
    };
    assert_eq!(body.len(), 2);
    assert!(matches!(body[1].kind, StmtKind::Return(Some(_))));
}

#[test]
fn match_subject_and_patterns_form_tuples_on_commas() {
    let source = "def f(a: Int, b: Int):\n    match a, b:\n    case 0, y:\n        pass\n";
    let cases = match_cases(source);
    let stmts = parse(source);
    let StmtKind::Def { body, .. } = &stmts[0].kind else {
        panic!("expected a def");
    };
    assert!(matches!(
        &body[0].kind,
        StmtKind::Match { subject: Expr { kind: ExprKind::TupleLit(items), .. }, .. } if items.len() == 2
    ));
    assert_eq!(
        cases[0].pattern,
        pat(MatchPatternKind::Tuple(vec![lit(0), bind("y")]))
    );
}

/// A literal pattern, and an `==` operand that is one literal token, keep
/// the token's source spelling, as upstream's literal nodes do; a
/// parenthesized or signed operand has none.
#[test]
fn literal_patterns_keep_their_spelling() {
    let cases = match_cases(
        "def f(x: Int):\n    match x:\n    case 0x4:\n        pass\n    case 0.50:\n        pass\n    case 'a':\n        pass\n    case True:\n        pass\n    case == 4:\n        pass\n    case == (4):\n        pass\n    case == -3:\n        pass\n    case \"a\" \"b\":\n        pass\n",
    );
    let spellings: Vec<Option<&str>> = cases
        .iter()
        .map(|case| match &case.pattern.kind {
            MatchPatternKind::Literal { spelling, .. }
            | MatchPatternKind::Equal { spelling, .. } => spelling.as_deref(),
            other => panic!("expected a literal or '==' pattern, got {other:?}"),
        })
        .collect();
    assert_eq!(
        spellings,
        vec![
            Some("0x4"),
            Some("0.50"),
            Some("'a'"),
            Some("True"),
            Some("4"),
            None,
            None,
            None
        ]
    );
}

/// A negative number literal is a literal pattern, as at the pin, with no
/// spelling of its own; the sign may stand apart from the literal.
#[test]
fn negative_number_literals_are_literal_patterns() {
    let cases =
        match_cases("def f(x: Int):\n    match x:\n    case -0x10 | - 2.5:\n        pass\n");
    let MatchPatternKind::Or(alternatives) = &cases[0].pattern.kind else {
        panic!(
            "expected an alternative pattern, got {:?}",
            cases[0].pattern.kind
        );
    };
    for alternative in alternatives {
        let MatchPatternKind::Literal { value, spelling } = &alternative.kind else {
            panic!("expected a literal pattern, got {:?}", alternative.kind);
        };
        assert!(matches!(value.kind, ExprKind::Prefix(PrefixOp::Neg, _)));
        assert_eq!(spelling, &None);
    }
}

#[test]
fn parses_pattern_forms_and_precedence() {
    // `|` binds tighter than `as`, which binds per comma element; a guard
    // follows the pattern; `==` takes a unary operand so a signed literal
    // and a call compare by value.
    let cases = match_cases(
        "def f(x: Int):\n    match x:\n    case 1 | 2 as k if k > 0:\n        pass\n    case == -3:\n        pass\n    case == f(1):\n        pass\n    case var v:\n        pass\n    case ref r:\n        pass\n",
    );
    assert_eq!(
        cases[0].pattern,
        pat(MatchPatternKind::As {
            pattern: Box::new(pat(MatchPatternKind::Or(vec![lit(1), lit(2)]))),
            name: "k".into(),
        })
    );
    assert!(cases[0].guard.is_some());
    assert_eq!(
        cases[1].pattern,
        pat(MatchPatternKind::Equal {
            value: Expr::from(ExprKind::Prefix(PrefixOp::Neg, int(3))),
            spelling: None,
        })
    );
    assert!(matches!(
        &cases[2].pattern.kind,
        MatchPatternKind::Equal {
            value: Expr {
                kind: ExprKind::Call { .. },
                ..
            },
            spelling: None,
        }
    ));
    assert_eq!(
        cases[3].pattern,
        pat(MatchPatternKind::Bind {
            name: "v".into(),
            mode: BindingMode::Var
        })
    );
    assert_eq!(
        cases[4].pattern,
        pat(MatchPatternKind::Bind {
            name: "r".into(),
            mode: BindingMode::Ref
        })
    );
}

#[test]
fn parses_structural_patterns() {
    let cases = match_cases(
        "def f(x: Int):\n    match x:\n    case (a, (b, _)):\n        pass\n    case [first, *rest, 0]:\n        pass\n    case Point(x=0, y=yv):\n        pass\n    case .some(ref s):\n        pass\n    case Optional.none:\n        pass\n    case {v=1} as whole:\n        pass\n    case ():\n        pass\n    case (n,):\n        pass\n    case [*var vs]:\n        pass\n    case [*_]:\n        pass\n",
    );
    assert_eq!(
        cases[0].pattern,
        pat(MatchPatternKind::Tuple(vec![
            bind("a"),
            pat(MatchPatternKind::Tuple(vec![
                bind("b"),
                pat(MatchPatternKind::Wildcard)
            ])),
        ]))
    );
    assert!(matches!(
        &cases[1].pattern.kind,
        MatchPatternKind::Sequence(items)
            if items.len() == 3
                && matches!(&items[1], SequencePattern::Star(rest) if **rest == bind("rest"))
                && matches!(&items[2], SequencePattern::Element(last) if **last == lit(0))
    ));
    assert!(matches!(
        &cases[2].pattern.kind,
        MatchPatternKind::Call { head: Expr { kind: ExprKind::Identifier(name), .. }, args, kwargs }
            if name == "Point" && args.is_empty() && kwargs.len() == 2 && kwargs[1].0 == "y"
    ));
    assert!(matches!(
        &cases[3].pattern.kind,
        MatchPatternKind::Call { head: Expr { kind: ExprKind::Member { field, .. }, .. }, args, kwargs }
            if field == "some" && args.len() == 1 && kwargs.is_empty()
    ));
    assert!(matches!(
        &cases[4].pattern.kind,
        MatchPatternKind::Head(Expr { kind: ExprKind::Member { field, .. }, .. }) if field == "none"
    ));
    assert!(matches!(
        &cases[5].pattern.kind,
        MatchPatternKind::As { pattern, name }
            if name == "whole" && matches!(&pattern.kind, MatchPatternKind::Fields(fields) if fields.len() == 1)
    ));
    assert_eq!(cases[6].pattern, pat(MatchPatternKind::Tuple(vec![])));
    assert_eq!(
        cases[7].pattern,
        pat(MatchPatternKind::Tuple(vec![bind("n")]))
    );
    // The star's operand is a closed pattern.
    assert_eq!(
        cases[8].pattern,
        pat(MatchPatternKind::Sequence(vec![SequencePattern::Star(
            Box::new(pat(MatchPatternKind::Bind {
                name: "vs".into(),
                mode: BindingMode::Var,
            }))
        )]))
    );
    assert_eq!(
        cases[9].pattern,
        pat(MatchPatternKind::Sequence(vec![SequencePattern::Star(
            Box::new(pat(MatchPatternKind::Wildcard))
        )]))
    );
}

#[test]
fn parses_parameterized_pattern_heads() {
    let cases = match_cases(
        "def f(x: Int):\n    match x:\n    case P[Int](a=z):\n        pass\n    case Optional[Int].some(z):\n        pass\n    case Optional[String].none:\n        pass\n",
    );
    assert!(matches!(
        &cases[0].pattern.kind,
        MatchPatternKind::Call { head, kwargs, .. }
            if head.bracket_application().is_some_and(|(name, args)| name == "P" && args.len() == 1)
                && matches!(head.kind, ExprKind::Index { .. })
                && kwargs.len() == 1
    ));
    let member_over_apply = |kind: &MatchPatternKind, case: &str| match kind {
        MatchPatternKind::Call { head, .. } | MatchPatternKind::Head(head) => matches!(
            &head.kind,
            ExprKind::Member { object, field }
                if field == case
                    && object.bracket_application().is_some_and(|(name, _)| name == "Optional")
        ),
        _ => false,
    };
    assert!(member_over_apply(&cases[1].pattern.kind, "some"));
    assert!(
        matches!(&cases[1].pattern.kind, MatchPatternKind::Call { args, .. } if args.len() == 1)
    );
    assert!(member_over_apply(&cases[2].pattern.kind, "none"));
    assert!(matches!(&cases[2].pattern.kind, MatchPatternKind::Head(_)));
    // A struct-pattern head needs its parentheses.
    let mut parser = Parser::new(Lexer::new(
        "def f(x: Int):\n    match x:\n    case P[Int]:\n        pass\n",
    ));
    assert!(parser.parse_program().is_err());
}

#[test]
fn mapping_patterns_are_rejected_with_upstreams_sentence() {
    for source in [
        "def f(x: Int):\n    match x:\n    case {\"a\": v}:\n        pass\n",
        "def f(x: Int):\n    match x:\n    case {k: v}:\n        pass\n",
    ] {
        let error = Parser::new(Lexer::new(source))
            .parse_program()
            .expect_err("a mapping pattern is rejected");
        assert!(
            error.to_string().contains(
                "expression is not a valid match pattern; use '==' to compare against its value"
            ),
            "{error}"
        );
    }
}

#[test]
fn match_pattern_bindings_are_listed_in_source_order() {
    let cases = match_cases(
        "def f(x: Int):\n    match x:\n    case (var a, [b, *c]) | (ref a, _) as d:\n        pass\n",
    );
    let bindings = cases[0].pattern.bindings();
    assert_eq!(
        bindings,
        vec![
            ("a", BindingMode::Var),
            ("b", BindingMode::Immutable),
            ("c", BindingMode::Immutable),
            ("a", BindingMode::Ref),
            ("d", BindingMode::Immutable),
        ]
    );
}

#[test]
fn rejects_malformed_match_forms() {
    for (source, needle) in [
        (
            "def f(x: Int):\n    match x:\n        pass\n",
            "expected a 'case' block",
        ),
        ("def f(x: Int):\n    case 1: pass\n", "outside of a 'match'"),
        (
            "def f(x: Int):\n    match x:\n    case -x: pass\n",
            "use '=='",
        ),
        (
            "def f(x: Int):\n    match x:\n    case -(3): pass\n",
            "use '=='",
        ),
        (
            "def f(x: Int):\n    match x:\n    case 0 as 1: pass\n",
            "name after 'as'",
        ),
        (
            "def f(x: Int):\n    match x:\n    case [a, *b, *c]: pass\n",
            "multiple starred",
        ),
        (
            "def f(x: Int):\n    match x:\n    case var ref y: pass\n",
            "redundant",
        ),
        (
            "def f(x: Int):\n    match x:\n    case P(x=0, x=1): pass\n",
            "already used",
        ),
        (
            "def f(x: Int):\n    match x:\n    case P(0, *y): pass\n",
            "positional or unpacked",
        ),
    ] {
        let mut parser = Parser::new(Lexer::new(source));
        let error = parser.parse_program().expect_err(source).to_string();
        assert!(error.contains(needle), "{source}: {error}");
    }
}

#[test]
fn parses_case_conditions_and_comptime_match() {
    let stmts = parse(
        "def f(x: Int):\n    if case (var a, 0) = get(1):\n        pass\n    elif case [b] = xs:\n        pass\n    elif x > 0:\n        pass\n    while case (k, 0) = get(x):\n        pass\n    comptime match x:\n        case 1:\n            pass\n        case _:\n            pass\n",
    );
    let StmtKind::Def { body, .. } = &stmts[0].kind else {
        panic!("expected a def");
    };
    let StmtKind::If { branches, .. } = &body[0].kind else {
        panic!("expected an if");
    };
    assert!(matches!(
        &branches[0].0,
        Condition::Case { pattern, value: Expr { kind: ExprKind::Call { .. }, .. } }
            if matches!(&pattern.kind, MatchPatternKind::Tuple(items) if items.len() == 2)
    ));
    assert!(matches!(&branches[1].0, Condition::Case { .. }));
    assert!(matches!(&branches[2].0, Condition::Expr(_)));
    assert!(matches!(
        &body[1].kind,
        StmtKind::While {
            cond: Condition::Case { .. },
            ..
        }
    ));
    assert!(matches!(
        &body[2].kind,
        StmtKind::ComptimeMatch { cases, .. } if cases.len() == 2
    ));
}

#[test]
fn comptime_if_case_parses_as_comptime_match() {
    let stmts = parse(
        "def f[n: Int]():\n    comptime if n > 9:\n        pass\n    elif case 3 = n:\n        pass\n    elif n > 5:\n        pass\n    else:\n        pass\n",
    );
    let StmtKind::Def { body, .. } = &stmts[0].kind else {
        panic!("expected a def");
    };
    let StmtKind::ComptimeIf {
        branches,
        orelse: Some(orelse),
    } = &body[0].kind
    else {
        panic!("expected a comptime if");
    };
    assert_eq!(branches.len(), 1);
    let StmtKind::ComptimeMatch {
        cases,
        if_case: true,
        ..
    } = &orelse[0].kind
    else {
        panic!("expected the case branch as a comptime match");
    };
    assert!(matches!(
        &cases[0].pattern.kind,
        MatchPatternKind::Literal { .. }
    ));
    assert!(matches!(&cases[1].pattern.kind, MatchPatternKind::Wildcard));
    assert!(matches!(
        &cases[1].body[0].kind,
        StmtKind::ComptimeIf { branches, orelse: Some(_) } if branches.len() == 1
    ));
}

// --- The `parse` convenience helper (parse-only front end) ---

#[test]
fn parse_helper_matches_parser() {
    let src = "var x: Int = 1\n";
    assert_eq!(mojito::parse(src).unwrap(), parse(src));
}

#[test]
fn parse_helper_surfaces_errors() {
    assert!(mojito::parse("var x: Int =\n").is_err());
}

// --- Augmented assignment ---

#[test]
fn parses_augmented_assignment() {
    assert_eq!(
        parse("x += 1\n")[0],
        Stmt::from(StmtKind::AugAssign {
            place: Expr::from(ExprKind::Identifier("x".into())),
            op: InfixOp::Add,
            value: int_expr(1)
        })
    );
    // A place target is allowed too.
    assert!(matches!(
        &parse("xs[0] *= 2\n")[0].kind,
        StmtKind::AugAssign {
            op: InfixOp::Mul,
            ..
        }
    ));
    assert!(matches!(
        &parse("grid[0, 1] += 2\n")[0].kind,
        StmtKind::AugAssign {
            place: Expr {
                kind: ExprKind::MultiIndex { .. },
                ..
            },
            ..
        }
    ));
    assert!(matches!(
        &parse("window[1:4] += 2\n")[0].kind,
        StmtKind::AugAssign {
            place: Expr {
                kind: ExprKind::Index { index, .. },
                ..
            },
            ..
        } if index.is_slice_literal()
    ));
    for (source, expected) in [
        ("x &= 1\n", InfixOp::BitAnd),
        ("x |= 2\n", InfixOp::BitOr),
        ("x ^= 3\n", InfixOp::BitXor),
        ("x <<= 4\n", InfixOp::Shl),
        ("x >>= 5\n", InfixOp::Shr),
    ] {
        assert!(matches!(
            &parse(source)[0].kind,
            StmtKind::AugAssign { op, .. } if *op == expected
        ));
    }
}

#[test]
fn parses_rebind_as_augmented_assignment_target() {
    assert!(matches!(
        &parse("rebind[Int](x) += 1\n")[0].kind,
        StmtKind::AugAssign {
            place: Expr {
                kind: ExprKind::Call { name, .. },
                ..
            },
            op: InfixOp::Add,
            ..
        } if name == "rebind"
    ));
}

#[test]
fn parses_rebind_as_assignment_target() {
    assert!(matches!(
        &parse("rebind[Int](x) = 7\n")[0].kind,
        StmtKind::SetPlace {
            place: Expr {
                kind: ExprKind::Call { name, .. },
                ..
            },
            ..
        } if name == "rebind"
    ));
}

// --- Walrus / named expression ---

#[test]
fn parses_walrus_as_named_expression() {
    assert_eq!(
        parse_expr("(n := 5)"),
        Expr::from(ExprKind::Named {
            target: ident("n"),
            value: int(5)
        })
    );
}

#[test]
fn walrus_binds_looser_than_comparison() {
    // `(n := a > b)` == `n := (a > b)`
    assert_eq!(
        parse_expr("(n := a > b)"),
        Expr::from(ExprKind::Named {
            target: ident("n"),
            value: bx(ExprKind::Infix(InfixOp::Gt, ident("a"), ident("b"))),
        })
    );
}

#[test]
fn parses_walrus_over_any_target() {
    assert_eq!(
        parse_expr("(xs[0] := 5)"),
        Expr::from(ExprKind::Named {
            target: bx(ExprKind::Index {
                object: ident("xs"),
                index: int(0),
            }),
            value: int(5),
        })
    );
    assert!(matches!(
        parse_expr("(1 := 5)").kind,
        ExprKind::Named { target, .. } if matches!(target.kind, ExprKind::Int(_))
    ));
}

// --- Inferred `var` (no annotation) ---

#[test]
fn parses_inferred_var_decl() {
    assert_eq!(
        parse("var x = 1 + 2")[0],
        Stmt::from(StmtKind::VarDecl {
            name: "x".into(),
            ty: None,
            value: Expr::from(ExprKind::Infix(InfixOp::Add, int(1), int(2))),
        })
    );
}

#[test]
fn annotated_var_still_parses_with_some_ty() {
    match &parse("var x: Int = 5")[0].kind {
        StmtKind::VarDecl { ty: Some(ty), .. } if matches!(&ty.kind, ExprKind::Identifier(name) if name == "Int") =>
            {}
        other => panic!("expected an annotated var decl, got {other:?}"),
    }
}

// --- Tuple literals ---

#[test]
fn parses_tuple_literals_and_grouping() {
    // A comma makes a tuple; a bare `(e)` is grouping (not a 1-tuple).
    assert_eq!(
        parse_expr("(1, 2, 3)"),
        Expr::from(ExprKind::TupleLit(vec![
            int_expr(1),
            int_expr(2),
            int_expr(3)
        ]))
    );
    assert_eq!(
        parse_expr("(1 + 2)"),
        Expr::from(ExprKind::Infix(InfixOp::Add, int(1), int(2)))
    );
    assert_eq!(parse_expr("()"), Expr::from(ExprKind::TupleLit(vec![])));
    // Trailing comma: `(a,)` is a 1-tuple.
    assert_eq!(
        parse_expr("(7,)"),
        Expr::from(ExprKind::TupleLit(vec![int_expr(7)]))
    );
}

#[test]
fn parses_bare_comma_tuple_displays() {
    assert_eq!(
        parse_expr("1, \"one\"\n"),
        Expr::from(ExprKind::TupleLit(vec![
            int_expr(1),
            Expr::from(ExprKind::Str("one".into())),
        ]))
    );
    assert!(matches!(
        &parse("var pair = 2, 3\n")[0].kind,
        StmtKind::VarDecl {
            value: Expr {
                kind: ExprKind::TupleLit(elements),
                ..
            },
            ..
        } if elements.len() == 2
    ));
    assert!(matches!(
        &parse("def pair() -> Tuple[Int, Int]:\n    return 4, 5\n")[0].kind,
        StmtKind::Def { body, .. }
            if matches!(&body[0].kind, StmtKind::Return(Some(Expr { kind: ExprKind::TupleLit(elements), .. })) if elements.len() == 2)
    ));
}

// --- Function-argument forms (parsed; semantics deferred) ---

/// Extract a `def`'s params + marker positions from a one-def program.
fn def_params(src: &str) -> (Vec<FnParam>, Option<usize>, Option<usize>) {
    match parse(src).into_iter().next().unwrap().kind {
        StmtKind::Def {
            params,
            positional_only,
            keyword_only,
            ..
        } => (params, positional_only, keyword_only),
        other => panic!("expected a def, got {other:?}"),
    }
}

#[test]
fn parses_default_argument_value() {
    let (params, _, _) =
        def_params("def my_pow(base: Int, exp: Int = 2) -> Int:\n    return base\n");
    assert_eq!(params[0].default, None);
    assert_eq!(params[1].default, Some(int_expr(2)));
    assert_eq!(params[1].kind, ParamKind::Regular);
}

#[test]
fn parses_variadic_and_kw_variadic() {
    let (p, _, _) = def_params("def sum(*values: Int) -> Int:\n    return 0\n");
    assert_eq!(p[0].kind, ParamKind::Variadic);
    assert_eq!(p[0].name, "values");
    let (p, _, _) = def_params("def opts(var **kw: Int):\n    pass\n");
    assert_eq!(p[0].kind, ParamKind::KwVariadic);
    assert_eq!(p[0].convention, Some(ArgConvention::Var));
    let error = mojito::parse("def opts(**kw: Int):\n    pass\n").expect_err("bare ** must reject");
    assert!(format!("{error}").contains("var **name: Type"));
}

#[test]
fn parses_generic_method_keyword_collectors_and_forwarding() {
    let parsed = parse(
        "struct Relay:\n    def target[T: Copyable & Movable & Deinitable](self, var **options: T):\n        pass\n    def forward(self, var **options: Int):\n        self.target(**options^)\n",
    );
    let StmtKind::Struct { methods, .. } = &parsed[0].kind else {
        panic!("expected struct declaration")
    };
    assert_eq!(methods[0].type_params[0].name, "T");
    assert_eq!(methods[0].params[0].kind, ParamKind::KwVariadic);
    assert_eq!(methods[1].params[0].kind, ParamKind::KwVariadic);
    assert!(matches!(
        &methods[1].body[0].kind,
        StmtKind::Expr(Expr {
            kind: ExprKind::MethodCall { kwargs, .. },
            ..
        }) if kwargs.len() == 1 && kwargs[0].is_forwarded()
    ));
}

#[test]
fn retains_variadic_type_pack_declarations_and_uses() {
    let parsed =
        parse("def count[*ArgTypes: AnyType](*args: *ArgTypes) -> Int:\n    return len(args)\n");
    let StmtKind::Def {
        type_params,
        params,
        ..
    } = &parsed[0].kind
    else {
        panic!("expected function declaration")
    };
    assert_eq!(type_params[0].name, "*ArgTypes");
    assert_eq!(
        params[0].ty,
        Expr::from(ExprKind::Spread(ident("ArgTypes")))
    );
}

#[test]
fn keeps_the_qualified_pack_spread_apart_from_the_bare_one() {
    // `*Self.Ts` is the struct's own pack spelled from inside a member; the
    // parser keeps it distinct from a bare `*Ts` so the elaborator can reject
    // the bare spelling in a member.
    let parsed = parse(
        "struct Pair[*Ts: Movable]:\n    var storage: Tuple[*Self.Ts]\n\n    def __init__(out self, var *args: *Self.Ts):\n        self.storage = Tuple[*Self.Ts](*args^)\n",
    );
    let StmtKind::Struct {
        fields, methods, ..
    } = &parsed[0].kind
    else {
        panic!("expected struct declaration")
    };
    let spread = ParamArg::Value(Expr::from(ExprKind::Spread(Box::new(Expr::from(
        ExprKind::Member {
            object: ident("Self"),
            field: "Ts".into(),
        },
    )))));
    assert_eq!(
        fields[0].ty.bracket_operands(),
        Some((&*ident("Tuple"), vec![spread.clone()]))
    );
    assert!(
        matches!(&methods[0].params[0].ty.kind, ExprKind::Spread(operand)
            if operand.self_member() == Some("Ts")),
        "the annotation is the spread expression"
    );
    let StmtKind::SetPlace { value, .. } = &methods[0].body[0].kind else {
        panic!("expected the field store")
    };
    assert!(
        matches!(&value.kind, ExprKind::Call { name, param_args, .. }
            if name == "Tuple" && param_args == std::slice::from_ref(&spread)),
        "got {value:?}"
    );
}

#[test]
fn parses_a_spread_of_a_type_list_expression() {
    // A spread of anything but a pack itself is a value argument holding
    // the spread expression: a reversal, a concatenation, and their chains.
    let parsed = parse(
        "struct Pair[*Ts: Movable]:\n    def flip(self) -> Tuple[*Self.Ts.reverse()]:\n        pass\n\n    def join[*Us: Movable](self, other: Tuple[*Us]) -> Tuple[*TypeList._concat[Self.Ts.values, Us.values]()]:\n        pass\n\ndef flip[*Ts: Movable](t: Tuple[*Ts]) -> Tuple[*Ts.reverse()]:\n    pass\n",
    );
    let spread_operand = |annotation: &Option<Expr>| -> Expr {
        let Some((object, arguments)) = annotation.as_ref().and_then(Expr::bracket_operands) else {
            panic!("expected a Tuple annotation, got {annotation:?}")
        };
        assert_eq!(object, &*ident("Tuple"));
        let [ParamArg::Value(spread)] = arguments.as_slice() else {
            panic!("expected one spread argument, got {arguments:?}")
        };
        let ExprKind::Spread(operand) = &spread.kind else {
            panic!("expected a spread, got {spread:?}")
        };
        (**operand).clone()
    };
    let StmtKind::Struct { methods, .. } = &parsed[0].kind else {
        panic!("expected struct declaration")
    };
    assert!(matches!(
        &spread_operand(&methods[0].ret).kind,
        ExprKind::MethodCall { object, method, .. }
            if method == "reverse"
                && matches!(&object.kind, ExprKind::Member { field, .. } if field == "Ts")
    ));
    let ExprKind::Invoke {
        callee, param_args, ..
    } = spread_operand(&methods[1].ret).kind
    else {
        panic!("expected a `_concat` application")
    };
    assert!(matches!(&callee.kind, ExprKind::Member { field, .. } if field == "_concat"));
    // `Self.Ts.values` and `Us.values` are both value arguments.
    assert!(matches!(
        param_args.as_slice(),
        [ParamArg::Value(own), ParamArg::Value(other)]
            if matches!(&own.kind, ExprKind::Member { field, .. } if field == "values")
                && matches!(&other.kind, ExprKind::Member { field, .. } if field == "values")
    ));
    let StmtKind::Def { ret, .. } = &parsed[1].kind else {
        panic!("expected function declaration")
    };
    assert!(matches!(
        &spread_operand(ret).kind,
        ExprKind::MethodCall { method, .. } if method == "reverse"
    ));
    // In expression position the bracket is one operand, the spread, which
    // the checker classifies by what `Tuple` denotes.
    assert!(matches!(
        &parse_expr("Tuple[*Ts.reverse()]").kind,
        ExprKind::Index { object, index }
            if matches!(&object.kind, ExprKind::Identifier(name) if name == "Tuple")
                && matches!(index.kind, ExprKind::Spread(_))
    ));
    mojito::parse("def bad(t: Tuple[*]):\n    pass\n").expect_err("a bare '*' must reject");
}

#[test]
fn parses_a_self_rooted_chain_continued_by_an_operator_as_a_subscript() {
    // `Self.Ts.length - 1 - i` starts as a type-shaped chain; the operator
    // makes it the index expression it is.
    let index = match parse_expr("storage[Self.Ts.length - 1 - i]").kind {
        ExprKind::Index { index, .. } => *index,
        other => panic!("expected a subscript, got {other:?}"),
    };
    assert!(matches!(index.kind, ExprKind::Infix(..)), "got {index:?}");
}

#[test]
fn parses_a_static_call_on_a_type_as_a_parameter_argument() {
    // `Self.width()` and `Grid[n].cells()` start as type-shaped arguments;
    // the call makes each the value expression it is.
    let arguments = |source: &str| {
        let expression = parse_expr(source);
        expression.bracket_application().map_or_else(
            || panic!("expected a bracket application, got {expression:?}"),
            |(_, args)| args.into_owned(),
        )
    };
    let on_self = arguments("SIMD[DType.int32, Self.width()]");
    assert!(
        matches!(&on_self[1], ParamArg::Value(Expr {
                kind: ExprKind::MethodCall { object, method, args, .. },
                ..
            }) if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self")
                && method == "width"
                && args.is_empty()),
        "got {on_self:?}"
    );
    // A call ending a `Self`-rooted member chain is the method call on the
    // chain's last member.
    let on_member = arguments("SIMD[DType.int8, Self.l.doubled()]");
    assert!(
        matches!(&on_member[1], ParamArg::Value(Expr {
                kind: ExprKind::MethodCall { object, method, args, .. },
                ..
            }) if matches!(&object.kind, ExprKind::Member { object, field }
                if field == "l"
                    && matches!(&object.kind, ExprKind::Identifier(name) if name == "Self"))
                && method == "doubled"
                && args.is_empty()),
        "got {on_member:?}"
    );
    let on_instance = arguments("SIMD[DType.int32, Grid[n].cells(2) + 1]");
    let ParamArg::Value(Expr {
        kind: ExprKind::Infix(_, call, _),
        ..
    }) = &on_instance[1]
    else {
        panic!("expected an operator over the call, got {on_instance:?}");
    };
    assert!(
        matches!(&call.kind, ExprKind::MethodCall { object, method, args, .. }
            if matches!(&object.kind, ExprKind::Index { object, .. }
                if matches!(&object.kind, ExprKind::Identifier(name) if name == "Grid"))
                && method == "cells"
                && args.len() == 1),
        "got {call:?}"
    );
    // An applied type with no member is a subscript expression too.
    assert!(matches!(
        arguments("Pair[Grid[n], Int]").as_slice(),
        [
            ParamArg::Value(Expr {
                kind: ExprKind::Index { .. },
                ..
            }),
            ParamArg::Value(Expr {
                kind: ExprKind::Identifier(name),
                ..
            })
        ] if name == "Int"
    ));
}

#[test]
fn parses_a_capitalized_subscript_operand_as_one_expression() {
    // `L[1] * 2` is one operand whatever the capitalization of `L`.
    let ExprKind::Call {
        param_args: args, ..
    } = parse_expr("materialize[L[1] * 2]()").kind
    else {
        panic!("expected a call");
    };
    assert!(
        matches!(args.as_slice(), [ParamArg::Value(Expr {
                kind: ExprKind::Infix(_, left, right),
                ..
            })] if matches!(&left.kind, ExprKind::Index { object, .. }
                if matches!(&object.kind, ExprKind::Identifier(name) if name == "L"))
                && matches!(right.kind, ExprKind::Int(_))),
        "got {args:?}"
    );
}

#[test]
fn parses_positional_only_and_keyword_only_markers() {
    let (p, slash, star) = def_params("def mn(a: Int, b: Int, /) -> Int:\n    return a\n");
    assert_eq!(p.len(), 2);
    assert_eq!(slash, Some(2));
    assert_eq!(star, None);
    let (p, slash, star) = def_params("def kw(a: Int, *, d: Bool) -> Int:\n    return a\n");
    assert_eq!(p.len(), 2); // a and d; the bare `*` is a marker, not a param
    assert_eq!(slash, None);
    assert_eq!(star, Some(1));
}

#[test]
fn parses_argument_conventions() {
    let (p, _, _) =
        def_params("def f(mut x: Int, var y: String, out z: Bool, imm w: Int):\n    pass\n");
    assert_eq!(p[0].convention, Some(ArgConvention::Mut));
    assert_eq!(p[1].convention, Some(ArgConvention::Var));
    assert_eq!(p[2].convention, Some(ArgConvention::Out));
    assert_eq!(p[3].convention, Some(ArgConvention::Imm));
}

#[test]
fn convention_word_stays_usable_as_a_param_name() {
    // `read` followed by `:` is the parameter name, not a convention.
    let (p, _, _) = def_params("def f(read: Int, mut: Bool):\n    pass\n");
    assert_eq!(p[0].name, "read");
    assert_eq!(p[0].convention, None);
    assert_eq!(p[1].name, "mut");
    assert_eq!(p[1].convention, None);
    // `ref` too — contextual, still a usable name when followed by `:`.
    let (p, _, _) = def_params("def g(ref: Int):\n    pass\n");
    assert_eq!(p[0].name, "ref");
    assert_eq!(p[0].convention, None);
}

#[test]
fn rejects_removed_read_convention_with_migration_diagnostic() {
    // Upstream made `read` a hard error (2026-08): `'read' was removed; use
    // 'imm'`. Every convention position rejects with the targeted message;
    // `read` as a parameter NAME (`read: Int`) stays usable above.
    for source in [
        "def f(read b: Int) -> Int:\n    return b\n",
        "struct S:\n    def m(read self):\n        pass\n",
        "def outer():\n    var a = 1\n    def inner() {read a}:\n        pass\n",
        "def f(cb: def(read Int) -> Int):\n    pass\n",
    ] {
        let error = mojito::parse(source).unwrap_err().to_string();
        assert!(
            error.contains("'read' was removed; use 'imm'"),
            "missing migration diagnostic for {source:?}: {error}"
        );
    }
}

#[test]
fn parses_ref_convention_with_optional_origin() {
    // `ref x` and `ref[origin] x` both give the Ref convention; the origin
    // specifier (an expression, or `_`) is retained.
    let (p, _, _) = def_params("def f(ref a: Int, ref[b] c: Int, ref[_] d: Int):\n    pass\n");
    assert_eq!(p[0].convention, Some(ArgConvention::Ref));
    assert_eq!(p[0].name, "a");
    assert_eq!(p[1].convention, Some(ArgConvention::Ref));
    assert_eq!(p[1].name, "c");
    assert!(matches!(
        p[1].origin.as_deref(),
        Some([Expr { kind: ExprKind::Identifier(name), .. }]) if name == "b"
    ));
    assert_eq!(p[2].convention, Some(ArgConvention::Ref));
    assert_eq!(p[2].name, "d");
}

#[test]
fn parses_origin_unions_parameters_and_reference_bindings() {
    let source = "def pick[is_mutable: Bool, //, origin: Origin[mut=is_mutable]](ref[origin] a: String, ref[a, origin_of(a)] b: String) -> ref[a, b] String:\n    ref selected = a\n    return selected\n";
    let stmts = parse(source);
    let StmtKind::Def {
        type_params,
        params,
        ret,
        ret_reference,
        body,
        ..
    } = &stmts[0].kind
    else {
        panic!("expected a def");
    };
    assert_eq!(type_params[0].name, "is_mutable");
    assert_eq!(type_params[1].name, "origin");
    assert_eq!(
        type_params[1].type_keyword_name("mut").as_deref(),
        Some("is_mutable")
    );
    assert!(type_params[0].infer_only);
    assert!(!type_params[1].infer_only);
    assert_eq!(params[0].convention, Some(ArgConvention::Ref));
    assert_eq!(params[1].convention, Some(ArgConvention::Ref));
    assert_eq!(ret.as_ref(), Some(&*ident("String")));
    assert_eq!(ret_reference.as_ref().map(Vec::len), Some(2));
    assert!(matches!(
        &body[0].kind,
        StmtKind::RefDecl { name, .. } if name == "selected"
    ));
}

#[test]
fn records_imm_and_mut_origin_binders_as_spelled() {
    // Upstream's `ImmOrigin` / `MutOrigin` are library aliases of `Origin`,
    // so the parser records the bound as spelled; preparation resolves it.
    let source = "struct Named[T: AnyType, o: ImmOrigin]:\n    var p: Pointer[Self.T, Self.o]\n\ndef bump[o: MutOrigin](p: Pointer[Int, o]):\n    pass\n";
    let stmts = parse(source);
    let StmtKind::Struct { type_params, .. } = &stmts[0].kind else {
        panic!("expected a struct");
    };
    assert_eq!(
        type_params[1].bound_names().collect::<Vec<_>>(),
        vec!["ImmOrigin"]
    );
    assert!(type_params[1].value_type.is_none());
    let StmtKind::Def { type_params, .. } = &stmts[1].kind else {
        panic!("expected a def");
    };
    assert_eq!(
        type_params[0].bound_names().collect::<Vec<_>>(),
        vec!["MutOrigin"]
    );
    assert!(type_params[0].value_type.is_none());
}

#[test]
fn parses_ref_self_receiver() {
    // `ref self` (with an optional discarded origin) is recognized as a receiver.
    let stmts = parse(
        "struct S:\n    def get(ref self) -> Int:\n        return 0\n    def peek(ref[o] self) -> Int:\n        return 0\n",
    );
    match &stmts[0].kind {
        StmtKind::Struct { methods, .. } => {
            assert_eq!(methods[0].self_convention, Some(ArgConvention::Ref));
            assert!(methods[0].has_self);
            assert_eq!(methods[1].self_convention, Some(ArgConvention::Ref));
            assert_eq!(methods[1].self_origin.as_ref().map(Vec::len), Some(1));
        }
        other => panic!("expected a struct, got {other:?}"),
    }
}

#[test]
fn parses_an_annotated_self_receiver() {
    // `out self: W[2]` refines an initializer's result; `mut self: Self`
    // spells the receiver's own type.
    let stmts = parse(
        "struct W[n: Int]:\n    def __init__(out self: W[2], *, two: Int):\n        pass\n    def f(mut self: Self):\n        pass\n    def g(self):\n        pass\n",
    );
    let StmtKind::Struct { methods, .. } = &stmts[0].kind else {
        panic!("expected a struct");
    };
    assert_eq!(methods[0].self_convention, Some(ArgConvention::Out));
    assert!(
        matches!(methods[0].self_type.as_ref().and_then(Expr::bracket_operands), Some((object, args)) if *object == *ident("W") && args.len() == 1)
    );
    assert_eq!(methods[0].params.len(), 1);
    assert!(
        methods[1]
            .self_type
            .as_ref()
            .is_some_and(Expr::is_self_annotation)
    );
    assert!(methods[2].self_type.is_none());

    let stmts = parse("trait T:\n    def __init__(out self: Self, *, x: Int):\n        ...\n");
    let StmtKind::Trait { methods, .. } = &stmts[0].kind else {
        panic!("expected a trait");
    };
    assert!(
        methods[0]
            .self_type
            .as_ref()
            .is_some_and(Expr::is_self_annotation)
    );
}

#[test]
fn parses_an_initializer_receiver_after_other_arguments() {
    // An `out self` may follow the arguments its refined type reads; it is
    // no parameter, and the markers keep indexing the parameters.
    let stmts = parse(
        "struct W[T: AnyType]:\n    def __init__[I: Iterable](ref it: I, /, out self: W[I.E], *, k: Int):\n        pass\n    def __init__(n: Int, out self):\n        pass\n",
    );
    let StmtKind::Struct { methods, .. } = &stmts[0].kind else {
        panic!("expected a struct");
    };
    assert!(methods[0].has_self);
    assert_eq!(methods[0].self_convention, Some(ArgConvention::Out));
    assert!(
        matches!(methods[0].self_type.as_ref().and_then(Expr::bracket_operands), Some((object, _)) if *object == *ident("W"))
    );
    assert_eq!(methods[0].receiver_index, 1);
    let names: Vec<_> = methods[0].params.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["it", "k"]);
    assert_eq!(methods[0].positional_only, Some(1));
    assert_eq!(methods[0].keyword_only, Some(1));
    assert!(methods[1].has_self);
    assert_eq!(methods[1].receiver_index, 1);
    assert!(
        methods[1]
            .self_type
            .as_ref()
            .is_some_and(Expr::is_self_annotation)
    );
}

#[test]
fn parses_an_initializer_result_as_its_out_self() {
    // An `__init__` with no `self` that declares its result is the
    // initializer whose `out self` is that result, after every parameter;
    // any other method keeps its result.
    let stmts = parse(
        "struct W[n: Int]:\n    def __init__(x: W[_], *, k: Int) -> W[x.n + 1]:\n        return {}\n    @staticmethod\n    def make(x: Int) -> W[1]:\n        return {}\n",
    );
    let StmtKind::Struct { methods, .. } = &stmts[0].kind else {
        panic!("expected a struct");
    };
    assert!(methods[0].has_self);
    assert_eq!(methods[0].self_convention, Some(ArgConvention::Out));
    assert!(
        matches!(methods[0].self_type.as_ref().and_then(Expr::bracket_operands), Some((object, _)) if *object == *ident("W"))
    );
    assert_eq!(methods[0].receiver_index, 2);
    assert!(methods[0].ret.is_none());
    assert!(!methods[1].has_self);
    assert!(methods[1].ret.is_some());
}

#[test]
fn rejects_an_initializer_receiver_after_other_arguments_unless_out() {
    let mut parser = Parser::new(Lexer::new(
        "struct W:\n    def __init__(n: Int, mut self: Self):\n        pass\n",
    ));
    assert!(parser.parse_program().is_err());
}

#[test]
fn rejects_a_receiver_annotation_without_a_type() {
    let mut parser = Parser::new(Lexer::new(
        "struct W:\n    def f(out self:, x: Int):\n        pass\n",
    ));
    assert!(parser.parse_program().is_err());
}

#[test]
fn parses_ref_return_type() {
    // `-> ref[origin] T` is the result's `ref` convention over the
    // referent annotation, as upstream reads a result.
    let stmts = parse("def f(x: Int) -> ref[origin_of(x)] Int:\n    return x\n");
    match &stmts[0].kind {
        StmtKind::Def {
            ret, ret_reference, ..
        } => {
            assert_eq!(ret.as_ref(), Some(&*ident("Int")));
            assert_eq!(ret_reference.as_ref().map(Vec::len), Some(1));
        }
        other => panic!("expected a def, got {other:?}"),
    }
}

#[test]
fn parses_ref_result_conventions_as_upstream() {
    // The referent is one whole annotation expression.
    let stmts = parse("def f(ref x: Int) -> ref[x] Int if True else Int:\n    return x\n");
    let StmtKind::Def {
        ret, ret_reference, ..
    } = &stmts[0].kind
    else {
        panic!("expected a def");
    };
    assert!(ret_reference.is_some());
    assert!(matches!(
        ret.as_ref().map(|ret| &ret.kind),
        Some(ExprKind::IfExpr { .. })
    ));
    // A function type's result carries the convention too.
    let stmts = parse("def g(h: def(ref x: Int) -> ref[x] Int):\n    pass\n");
    let StmtKind::Def { params, .. } = &stmts[0].kind else {
        panic!("expected a def");
    };
    let ExprKind::FunctionType(callable) = &params[0].ty.kind else {
        panic!("expected a function type");
    };
    assert!(callable.ret_reference.is_some());
    assert_eq!(callable.ret.kind, ExprKind::Identifier("Int".into()));
}

#[test]
fn rejects_ref_outside_a_result_or_parameter_convention() {
    for (source, message) in [
        (
            "def f(ref x: Int) -> ref Int:\n    return x\n",
            Some("'ref' result requires an origin specifier"),
        ),
        (
            "var g: def() thin -> ref Int\n",
            Some("'ref' result requires an origin specifier"),
        ),
        (
            "struct S[o: Origin[mut=False]]:\n    var f: ref Int\n",
            Some("'ref' patterns are only valid on the left side of an assignment"),
        ),
        (
            "struct S[o: Origin[mut=False]]:\n    var f: ref[Self.o] Int\n",
            Some("'ref' patterns are only valid on the left side of an assignment"),
        ),
        ("def f(a: Int):\n    var x: ref[a] Int = a\n", None),
        ("def f(x: ref[MutAnyOrigin] Int):\n    pass\n", None),
    ] {
        let error = Parser::new(Lexer::new(source))
            .parse_program()
            .expect_err(source)
            .to_string();
        if let Some(message) = message {
            assert!(error.contains(message), "{source}: {error}");
        }
    }
}

#[test]
fn parses_keyword_call_arguments() {
    assert_eq!(
        parse_expr("f(a=1, b=2)"),
        Expr::from(ExprKind::Call {
            name: "f".into(),
            param_args: vec![],
            args: vec![],
            kwargs: vec![
                KwArg {
                    name: "a".into(),
                    value: int_expr(1)
                },
                KwArg {
                    name: "b".into(),
                    value: int_expr(2)
                },
            ],
        })
    );
    assert_eq!(
        parse_expr("f(a: 1, b: 2)"),
        Expr::from(ExprKind::Call {
            name: "f".into(),
            param_args: vec![],
            args: vec![],
            kwargs: vec![
                KwArg {
                    name: "a".into(),
                    value: int_expr(1)
                },
                KwArg {
                    name: "b".into(),
                    value: int_expr(2)
                },
            ],
        })
    );
    // Mixed: positional then keyword.
    assert_eq!(
        parse_expr("f(1, b=2)"),
        Expr::from(ExprKind::Call {
            name: "f".into(),
            param_args: vec![],
            args: vec![int_expr(1)],
            kwargs: vec![KwArg {
                name: "b".into(),
                value: int_expr(2)
            }],
        })
    );
}

#[test]
fn rejects_positional_after_keyword_argument() {
    let mut parser = Parser::new(Lexer::new("f(a=1, 2)\n"));
    assert!(parser.parse_program().is_err());
}

#[test]
fn parses_transferred_keyword_dictionary_forwarding() {
    assert_eq!(
        parse_expr("f(prefix=1, **kwargs^)"),
        Expr::from(ExprKind::Call {
            name: "f".into(),
            param_args: vec![],
            args: vec![],
            kwargs: vec![
                KwArg {
                    name: "prefix".into(),
                    value: int_expr(1),
                },
                KwArg {
                    name: mojito::ast::FORWARDED_KWARGS_NAME.into(),
                    value: Expr::from(ExprKind::Transfer(ident("kwargs"))),
                },
            ],
        })
    );

    let mut parser = Parser::new(Lexer::new("f(**kwargs)\n"));
    assert!(parser.parse_program().is_err());
}

// --- Expressions: ternary, chained comparison, slices (parsed; semantics deferred) ---

#[test]
fn parses_conditional_expression() {
    assert_eq!(
        parse_expr("a if c else b"),
        Expr::from(ExprKind::IfExpr {
            cond: ident("c"),
            then_branch: ident("a"),
            else_branch: ident("b"),
        })
    );
}

#[test]
fn conditional_expression_nests_right() {
    // a if p else b if q else c  ==  a if p else (b if q else c)
    assert_eq!(
        parse_expr("a if p else b if q else c"),
        Expr::from(ExprKind::IfExpr {
            cond: ident("p"),
            then_branch: ident("a"),
            else_branch: bx(ExprKind::IfExpr {
                cond: ident("q"),
                then_branch: ident("b"),
                else_branch: ident("c"),
            }),
        })
    );
}

#[test]
fn parses_chained_comparison() {
    // 0 <= i < n  becomes a Compare node with two links.
    assert_eq!(
        parse_expr("0 <= i < n"),
        Expr::from(ExprKind::Compare {
            first: int(0),
            rest: vec![
                (InfixOp::Le, Expr::from(ExprKind::Identifier("i".into()))),
                (InfixOp::Lt, Expr::from(ExprKind::Identifier("n".into()))),
            ],
        })
    );
}

#[test]
fn single_comparison_stays_infix() {
    // A lone comparison is unchanged (not a Compare node).
    assert_eq!(
        parse_expr("a < b"),
        Expr::from(ExprKind::Infix(InfixOp::Lt, ident("a"), ident("b")))
    );
    assert_eq!(
        parse_expr("a not in b"),
        Expr::from(ExprKind::Infix(InfixOp::NotIn, ident("a"), ident("b")))
    );
}

/// The slice literal `lower:upper:step`.
fn slice_literal(
    lower: Option<Box<Expr>>,
    upper: Option<Box<Expr>>,
    step: Option<Box<Expr>>,
) -> Expr {
    Expr::from(ExprKind::SliceLiteral { lower, upper, step })
}

#[test]
fn parses_keyword_slice_subscripts() {
    // A named bracket argument whose value is a slice literal is a keyword
    // argument (a MultiIndex with one Keyword argument), preserving omitted
    // operands and the explicit-stride marker.
    let keyword = |lower, upper, step| mojito::ast::SubscriptArg::Keyword {
        name: "byte".to_string(),
        value: slice_literal(lower, upper, step),
    };
    assert_eq!(
        parse_expr("s[byte=1:3]"),
        Expr::from(ExprKind::MultiIndex {
            object: ident("s"),
            args: vec![keyword(Some(int(1)), Some(int(3)), None)],
        })
    );
    assert_eq!(
        parse_expr("s[byte=:3]"),
        Expr::from(ExprKind::MultiIndex {
            object: ident("s"),
            args: vec![keyword(None, Some(int(3)), None)],
        })
    );
    assert_eq!(
        parse_expr("s[byte=::2]"),
        Expr::from(ExprKind::MultiIndex {
            object: ident("s"),
            args: vec![keyword(None, None, Some(int(2)))],
        })
    );
    // Mixed with a positional index the subscript stays a MultiIndex in
    // source order.
    assert_eq!(
        parse_expr("s[0, byte=1:]"),
        Expr::from(ExprKind::MultiIndex {
            object: ident("s"),
            args: vec![
                mojito::ast::SubscriptArg::Index(*int(0)),
                keyword(Some(int(1)), None, None),
            ],
        })
    );
}

#[test]
fn parses_slice_subscripts() {
    // A slice literal is one expression, the index of its subscript.
    let sliced = |lower, upper, step| {
        Expr::from(ExprKind::Index {
            object: ident("xs"),
            index: Box::new(slice_literal(lower, upper, step)),
        })
    };
    assert_eq!(
        parse_expr("xs[1:2]"),
        sliced(Some(int(1)), Some(int(2)), None)
    );
    assert_eq!(parse_expr("xs[::2]"), sliced(None, None, Some(int(2))));
    assert_eq!(
        parse_expr("xs[i:]"),
        sliced(Some(bx(ExprKind::Identifier("i".into()))), None, None)
    );
    // `None` is an operand like any expression, the lower one included.
    assert_eq!(
        parse_expr("xs[None:2:None]"),
        sliced(
            Some(bx(ExprKind::None)),
            Some(int(2)),
            Some(bx(ExprKind::None))
        )
    );

    assert_eq!(
        parse_expr("grid[row, 1:5:2]"),
        Expr::from(ExprKind::MultiIndex {
            object: ident("grid"),
            args: vec![
                mojito::ast::SubscriptArg::Index(Expr::from(ExprKind::Identifier("row".into(),))),
                mojito::ast::SubscriptArg::Index(slice_literal(
                    Some(Box::new(int_expr(1))),
                    Some(Box::new(int_expr(5))),
                    Some(Box::new(int_expr(2))),
                )),
            ],
        })
    );
}

#[test]
fn plain_index_is_not_a_slice() {
    assert_eq!(
        parse_expr("xs[i]"),
        Expr::from(ExprKind::Index {
            object: ident("xs"),
            index: ident("i")
        })
    );
}

// --- Decorators (general grammar) + dunder / receiver conventions ---

#[test]
fn parses_general_decorators_on_def() {
    let stmts = parse("@staticmethod\n@a.b(1, k=2)\ndef f(x: Int) -> Int:\n    return x\n");
    let StmtKind::Def { decorators, .. } = &stmts[0].kind else {
        panic!("expected a def")
    };
    assert_eq!(decorators.len(), 2);
    assert_eq!(decorators[0].path, vec!["staticmethod".to_string()]);
    assert_eq!(decorators[1].path, vec!["a".to_string(), "b".to_string()]);
    assert_eq!(decorators[1].args, vec![int_expr(1)]);
    assert_eq!(
        decorators[1].kwargs,
        vec![KwArg {
            name: "k".into(),
            value: int_expr(2)
        }]
    );
}

#[test]
fn parses_decorator_on_struct_and_keeps_fieldwise_init() {
    let stmts = parse("@value\n@fieldwise_init\nstruct P:\n    var x: Int\n");
    let StmtKind::Struct {
        decorators,
        fieldwise_init,
        ..
    } = &stmts[0].kind
    else {
        panic!("expected a struct")
    };
    assert_eq!(decorators.len(), 2);
    assert!(
        *fieldwise_init,
        "@fieldwise_init should still be recognized"
    );
}

#[test]
fn parses_receiver_conventions_and_static_methods() {
    let stmts = parse(
        "struct S:\n    var n: Int\n    def a(mut self):\n        pass\n    def b(out self):\n        pass\n    @staticmethod\n    def c(x: Int) -> Int:\n        return x\n",
    );
    let StmtKind::Struct { methods, .. } = &stmts[0].kind else {
        panic!("expected a struct")
    };
    assert_eq!(methods[0].self_convention, Some(ArgConvention::Mut));
    assert!(methods[0].has_self);
    assert_eq!(methods[1].self_convention, Some(ArgConvention::Out));
    assert!(methods[1].has_self);
    assert!(!methods[2].has_self, "@staticmethod has no self");
    assert_eq!(methods[2].decorators.len(), 1);
}

#[test]
fn parses_static_method_leading_self() {
    let stmts = parse(
        "struct S:\n    var n: Int\n    @staticmethod\n    def __init__[T: Intable, //](out self, *, from_t: T):\n        self.n = Int(from_t)\n    @staticmethod\n    def f(self, k: Int) -> Int:\n        return k\n",
    );
    let StmtKind::Struct { methods, .. } = &stmts[0].kind else {
        panic!("expected a struct")
    };
    assert!(
        methods[0].has_self,
        "an initializer's `out self` is its receiver"
    );
    assert_eq!(methods[0].self_convention, Some(ArgConvention::Out));
    assert_eq!(methods[0].params[0].name, "from_t");
    assert!(!methods[1].has_self, "a static method has no receiver");
    assert_eq!(methods[1].params[0].name, "self");
    assert_eq!(methods[1].params[0].ty, *ident("Self"));
    assert_eq!(methods[1].params[1].name, "k");
}

#[test]
fn rejects_unannotated_static_out_self_and_later_self() {
    for source in [
        "struct S:\n    @staticmethod\n    def mk(out self, y: Int):\n        pass\n",
        "struct S:\n    @staticmethod\n    def f(y: Int, self) -> Int:\n        return y\n",
    ] {
        assert!(mojito::parse(source).is_err(), "{source}");
    }
}

#[test]
fn parses_dunder_method_names() {
    let stmts = parse(
        "@fieldwise_init\nstruct V:\n    var x: Int\n    def __eq__(self, o: V) -> Bool:\n        return self.x == o.x\n",
    );
    let StmtKind::Struct { methods, .. } = &stmts[0].kind else {
        panic!("expected a struct")
    };
    assert_eq!(methods[0].name, "__eq__");
}

// --- Function/closure type annotations (parsed; semantics deferred) ---

/// Extract the function type annotating `var NAME: TYPE = expr`.
fn var_function_type(src: &str) -> FunctionTypeExpr {
    match parse(src).into_iter().next().unwrap().kind {
        StmtKind::VarDecl { ty: Some(ty), .. } => function_type(&ty),
        other => panic!("expected an annotated var decl, got {other:?}"),
    }
}

/// The function type an expression spells.
fn function_type(expr: &Expr) -> FunctionTypeExpr {
    match &expr.kind {
        ExprKind::FunctionType(callable) => (**callable).clone(),
        other => panic!("expected a function type, got {other:?}"),
    }
}

/// The parameter list and result of the generator type an expression spells.
fn generator_type(expr: &Expr) -> (Vec<TypeParam>, Expr) {
    match &expr.kind {
        ExprKind::GeneratorType { params, result } => (params.clone(), (**result).clone()),
        other => panic!("expected a generator type, got {other:?}"),
    }
}

/// A plain function type over unnamed regular parameters.
fn function_type_of(params: &[&str], ret: Expr, thin: bool, raises: bool) -> FunctionTypeExpr {
    FunctionTypeExpr {
        ret_reference: None,
        type_params: vec![],
        params: params
            .iter()
            .map(|ty| function_type_param(*ident(ty)))
            .collect(),
        ret,
        thin,
        raises,
        raises_type: None,
        where_clauses: vec![],
    }
}

const fn function_type_param(ty: Expr) -> FunctionTypeParam {
    FunctionTypeParam {
        name: None,
        kind: ParamKind::Regular,
        convention: None,
        origin: None,
        ty,
    }
}

#[test]
fn parses_leading_dot_contextual_members() {
    // `.red()` is a MethodCall over the compiler-internal `$contextual`
    // sentinel; `.red` a Member; postfix chains attach normally.
    let exprs = parse("var c = .red()\nvar m = .red\nvar b = .red().brighten(2)\n");
    let object_name = |expr: &Expr| -> String {
        match &expr.kind {
            ExprKind::MethodCall { object, .. } | ExprKind::Member { object, .. } => {
                match &object.kind {
                    ExprKind::Identifier(name) => name.clone(),
                    other => panic!("unexpected object {other:?}"),
                }
            }
            other => panic!("unexpected expression {other:?}"),
        }
    };
    let value = |stmt: &Stmt| -> Expr {
        match &stmt.kind {
            StmtKind::VarDecl { value, .. } => value.clone(),
            other => panic!("unexpected statement {other:?}"),
        }
    };
    assert_eq!(object_name(&value(&exprs[0])), "$contextual");
    assert_eq!(object_name(&value(&exprs[1])), "$contextual");
    // The chained call's outer object is the inner `.red()` MethodCall.
    let outer = value(&exprs[2]);
    let ExprKind::MethodCall { object, method, .. } = &outer.kind else {
        panic!("expected a chained method call");
    };
    assert_eq!(method, "brighten");
    assert_eq!(object_name(object), "$contextual");
}

#[test]
fn parses_function_type_where_clauses_bind_innermost() {
    // Trailing `where` clauses attach to the function type itself.
    let ty = var_function_type("var f: def[w: Int](Int) thin -> None where (w > 0, \"m\") = g\n");
    assert_eq!(ty.where_clauses.len(), 1);
    // A function-type RETURN type greedily consumes a following `where`
    // (upstream's innermost-binding rule).
    let ty =
        var_function_type("var f: def() thin -> def(Int) thin -> None where (True, \"m\") = g\n");
    assert_eq!(ty.where_clauses, [] as [mojito::Expr; 0]);
    assert_eq!(function_type(&ty.ret).where_clauses.len(), 1);
}

#[test]
fn parses_function_type_annotations() {
    let none = || Expr::from(ExprKind::None);
    assert_eq!(
        var_function_type("var f: def(Int) -> Int = g\n"),
        function_type_of(&["Int"], *ident("Int"), false, false)
    );
    // `thin` (non-capturing) after the parameter list, multiple params.
    assert_eq!(
        var_function_type("var h: def(Int, Bool) thin -> String = k\n"),
        function_type_of(&["Int", "Bool"], *ident("String"), true, false)
    );
    // No params + `raises` effect.
    assert_eq!(
        var_function_type("var n: def() raises -> None = m\n"),
        function_type_of(&[], none(), false, true)
    );
    // Current Mojo permits `-> None` to be omitted from callable types.
    assert_eq!(
        var_function_type("var sink: def(Int) thin = callback\n"),
        function_type_of(&["Int"], none(), true, false)
    );
}

#[test]
fn function_types_retain_the_var_keyword_variadic_role() {
    let ty = var_function_type("var callback: def(var **options: Int) -> Int = target\n");
    assert!(matches!(
        ty.params.as_slice(),
        [FunctionTypeParam {
            name: Some(name),
            kind: ParamKind::KwVariadic,
            convention: Some(ArgConvention::Var),
            ty: Expr { kind: ExprKind::Identifier(ty_name), .. },
            ..
        }] if name == "options" && ty_name == "Int"
    ));

    let error = mojito::parse("var callback: def(**options: Int) -> Int = target\n")
        .expect_err("bare function-type ** must reject");
    assert!(format!("{error}").contains("var **name: Type"));
}

#[test]
fn retains_callable_parameter_bounds_and_thin_effects() {
    let statements =
        parse("def invoke[F: def(Int) -> Int, sink: def(Int) thin](value: Int):\n    pass\n");
    let StmtKind::Def { type_params, .. } = &statements[0].kind else {
        panic!("expected a def");
    };
    assert_eq!(type_params.len(), 2);
    assert_eq!(type_params[0].bounds, [] as [mojito::Expr; 0]);
    let callable = function_type(type_params[0].callable_bound.as_ref().unwrap());
    assert!(!callable.thin);
    assert_eq!(callable.ret, *ident("Int"));
    let sink = function_type(type_params[1].callable_bound.as_ref().unwrap());
    assert!(sink.thin);
    assert_eq!(sink.ret, Expr::from(ExprKind::None));
}

#[test]
fn a_function_type_parameter_may_be_its_type_alone() {
    let statements = parse("def fill[F: def[Int, n: Int]() -> Int](f: F):\n    pass\n");
    let StmtKind::Def { type_params, .. } = &statements[0].kind else {
        panic!("expected a def");
    };
    let callable = function_type(type_params[0].callable_bound.as_ref().unwrap());
    assert_eq!(callable.type_params.len(), 2);
    assert_eq!(
        callable.type_params[0].bound_names().collect::<Vec<_>>(),
        vec!["Int"]
    );
    assert_ne!(callable.type_params[0].name, callable.type_params[1].name);
    assert_eq!(callable.type_params[1].name, "n");
    // A declaration's own list still names each parameter.
    let error = mojito::parse("def fill[Int]():\n    pass\n")
        .expect_err("a declaration's parameter needs a name and a bound");
    assert!(format!("{error}").contains("requires a ': bound'"));
}

#[test]
fn composes_a_function_type_after_trait_bounds() {
    let statements = parse(
        "def apply[F: ImplicitlyCopyable & RegisterPassable & def[w: Int](Int) -> Int, //](f: F):\n    pass\n",
    );
    let StmtKind::Def { type_params, .. } = &statements[0].kind else {
        panic!("expected a def");
    };
    assert_eq!(
        type_params[0].bound_names().collect::<Vec<_>>(),
        vec!["ImplicitlyCopyable", "RegisterPassable"]
    );
    assert!(type_params[0].infer_only);
    let callable = function_type(type_params[0].callable_bound.as_ref().unwrap());
    assert!(!callable.thin);
    assert_eq!(callable.ret, *ident("Int"));
}

#[test]
fn a_function_type_result_takes_a_later_composition() {
    // The pin reads the result as one expression, which takes the `&`: the
    // result is that expression, which the checker evaluates (and rejects).
    let result = |source: &str| {
        let statements = parse(source);
        let StmtKind::Def {
            type_params,
            params,
            ..
        } = &statements[0].kind
        else {
            panic!("expected a def");
        };
        let ty = type_params
            .first()
            .and_then(|param| param.callable_bound.as_ref())
            .unwrap_or(&params[0].ty);
        function_type(ty).ret
    };
    for (source, op) in [
        (
            "def f[F: def(Int) -> Int & Copyable](f: F):\n    pass\n",
            InfixOp::BitAnd,
        ),
        (
            "def f[F: Copyable & def(Int) -> Int & def(Int) -> Int](f: F):\n    pass\n",
            InfixOp::BitAnd,
        ),
        ("def f(x: def() -> Int == Int):\n    pass\n", InfixOp::Eq),
    ] {
        let ret = result(source);
        assert!(
            matches!(&ret.kind, ExprKind::Infix(found, ..) if *found == op),
            "{source}: {ret:?}"
        );
    }
}

#[test]
fn parses_a_type_parameter_bound_as_one_expression() {
    let params = |source: &str| {
        let statements = parse(source);
        let StmtKind::Def { type_params, .. } = &statements[0].kind else {
            panic!("expected a def");
        };
        type_params[0].clone()
    };
    assert_eq!(
        params("def f[x: (Int)]():\n    pass\n")
            .bound_names()
            .collect::<Vec<_>>(),
        ["Int"]
    );
    assert_eq!(
        params("def f[T: (Copyable & Movable)]():\n    pass\n")
            .bound_names()
            .collect::<Vec<_>>(),
        ["Copyable", "Movable"]
    );
    assert_eq!(
        params("def f[x: None]():\n    pass\n").value_type,
        Some(Expr::from(ExprKind::None))
    );
    let callable = params("def f[F: def(Int) & Copyable]():\n    pass\n");
    assert_eq!(callable.bound_names().collect::<Vec<_>>(), ["Copyable"]);
    assert!(matches!(
        callable.callable_bound.as_ref().map(|bound| &bound.kind),
        Some(ExprKind::FunctionType(_))
    ));
    let statements = parse("def f[m: Bool, o: Origin[mut=m]]():\n    pass\n");
    let StmtKind::Def { type_params, .. } = &statements[0].kind else {
        panic!("expected a def");
    };
    // `Origin[mut=m]` is a value type like any other application.
    assert_eq!(type_params[1].bounds, [] as [mojito::Expr; 0]);
    assert_eq!(
        type_params[1].type_keyword_name("mut").as_deref(),
        Some("m")
    );
    let alias = params("def f[o: ImmOrigin]():\n    pass\n");
    assert_eq!(alias.bound_names().collect::<Vec<_>>(), ["ImmOrigin"]);
    assert_eq!(alias.value_type, None);
}

#[test]
fn a_type_parameter_bound_no_spelling_converts_is_its_expression() {
    for (source, is_kind) in [
        (
            "def f[T: Copyable & Movable | Copyable]():\n    pass\n",
            (|kind| matches!(kind, ExprKind::Infix(InfixOp::BitOr, ..))) as fn(&ExprKind) -> bool,
        ),
        ("def f[x: 3]():\n    pass\n", |kind| {
            matches!(kind, ExprKind::Int(_))
        }),
        ("def f[x: Int if True else Int]():\n    pass\n", |kind| {
            matches!(kind, ExprKind::IfExpr { .. })
        }),
    ] {
        let statements = parse(source);
        let StmtKind::Def { type_params, .. } = &statements[0].kind else {
            panic!("expected a def");
        };
        assert!(
            type_params[0]
                .value_type
                .as_ref()
                .is_some_and(|value| is_kind(&value.kind)),
            "{source}: {:?}",
            type_params[0].value_type
        );
    }
}

#[test]
fn keeps_every_type_parameter_bound_composition_member() {
    // Each `&` member is the expression upstream evaluates; the check, not
    // the parser, requires it to be a trait.
    let statements = parse("def f[x: List[Int] & Copyable, T: m.Greet & Copyable]():\n    pass\n");
    let StmtKind::Def { type_params, .. } = &statements[0].kind else {
        panic!("expected a def");
    };
    assert_eq!(
        type_params[0].bounds,
        [parse_expr("List[Int]"), *ident("Copyable")]
    );
    assert_eq!(
        type_params[1].bounds,
        [parse_expr("m.Greet"), *ident("Copyable")]
    );
    let source = "def f[F: def(Int) & def(Float64)]():\n    pass\n";
    let error = mojito::parse(source).expect_err(source);
    assert!(
        error
            .to_string()
            .contains("trait composition must not contain more than one closure type"),
        "{source}: {error}"
    );
}

#[test]
fn an_annotation_is_one_expression() {
    let statements = parse("def g(x: (Int)) -> (Int):\n    return x\n");
    let StmtKind::Def { params, ret, .. } = &statements[0].kind else {
        panic!("expected a def");
    };
    assert_eq!(params[0].ty, *ident("Int"));
    assert_eq!(ret.as_ref(), Some(&*ident("Int")));
    let statements = parse("def g(x: 3):\n    pass\n");
    let StmtKind::Def { params, .. } = &statements[0].kind else {
        panic!("expected a def");
    };
    assert!(
        matches!(params[0].ty.kind, ExprKind::Int(_)),
        "{:?}",
        params[0].ty
    );
}

#[test]
fn an_annotation_reads_a_whole_conditional_expression() {
    let statements = parse(
        "def g(x: Int if True else Int) -> Int if True else Int:\n    var y: Int if True else Int = x\n    return y\n",
    );
    let StmtKind::Def {
        params, ret, body, ..
    } = &statements[0].kind
    else {
        panic!("expected a def");
    };
    let conditional = |ty: &Expr| matches!(ty.kind, ExprKind::IfExpr { .. });
    assert!(conditional(&params[0].ty), "{:?}", params[0].ty);
    assert!(ret.as_ref().is_some_and(conditional), "{ret:?}");
    let StmtKind::VarDecl { ty: Some(ty), .. } = &body[0].kind else {
        panic!("expected an annotated var, found {:?}", body[0].kind);
    };
    assert!(conditional(ty), "{ty:?}");
}

#[test]
fn a_generator_result_composition_is_one_expression() {
    let composition = |source: &str| {
        let statements = parse(source);
        let StmtKind::Comptime { value, .. } = &statements[0].kind else {
            panic!("expected a comptime");
        };
        generator_type(value).1
    };
    let pair = parse_expr("Copyable & Defaultable");
    assert_eq!(
        composition("comptime G = __generator_type[T: AnyType] Copyable & Defaultable\n"),
        pair
    );
    assert_eq!(
        composition("comptime G = __generator_type[T: AnyType] (Copyable & Defaultable)\n"),
        pair
    );
    assert_eq!(
        composition("comptime G = __generator_type[T: AnyType] A & B & C\n"),
        parse_expr("A & B & C")
    );
}

#[test]
fn infer_only_marker_applies_to_the_parameter_prefix() {
    let statements =
        parse("def select[first: Int, second: Bool, //, explicit: Int](value: Int):\n    pass\n");
    let StmtKind::Def { type_params, .. } = &statements[0].kind else {
        panic!("expected a def");
    };
    assert!(type_params[0].infer_only);
    assert!(type_params[1].infer_only);
    assert!(!type_params[2].infer_only);
}

#[test]
fn infer_only_marker_is_followed_by_a_comma_or_the_bracket() {
    // The pin: "expected ']' for parameter list".
    let error = mojito::parse("def f[T: Copyable, // U: AnyType](value: T):\n    pass\n")
        .expect_err("a parameter directly after `//` is rejected");
    assert!(
        error
            .to_string()
            .contains("expected ']' for parameter list"),
        "{error}"
    );
    assert!(mojito::parse("def f[T: Copyable, //](value: T):\n    pass\n").is_ok());
}

#[test]
fn positional_only_marker_parses_in_a_parameter_list() {
    // Upstream's `SIMD.slice[output_width: Int, /, *, offset: Int = 0]`.
    let statements =
        parse("def slice[output_width: Int, /, *, offset: Int = 0](value: Int):\n    pass\n");
    let StmtKind::Def { type_params, .. } = &statements[0].kind else {
        panic!("expected a def");
    };
    let names: Vec<_> = type_params
        .iter()
        .map(|param| param.name.as_str())
        .collect();
    assert_eq!(names, ["output_width", "offset"]);
    assert!(type_params.iter().all(|param| !param.infer_only));
    let error = mojito::parse("def f[a: Int, / b: Int]():\n    pass\n")
        .expect_err("a parameter directly after `/` is rejected");
    assert!(
        error
            .to_string()
            .contains("expected ']' for parameter list"),
        "{error}"
    );
}

#[test]
fn parses_parenthesized_from_imports() {
    assert_eq!(
        parse("from .backend import (\n    tile,\n    vectorize as vec,\n)\n"),
        vec![Stmt::from(StmtKind::FromImport {
            level: 1,
            path: vec!["backend".into()],
            names: ImportNames::Names(vec![iname("tile", None), iname("vectorize", Some("vec")),]),
        })]
    );
}

#[test]
fn diagnostic_parse_recovers_at_statement_boundaries() {
    let report = parse_diagnostics(
        "var first: = 1\nvar ok = 2\nvar second: = 3\nvar third: = 4\n",
        20,
    );
    assert!(report.errors.len() >= 3, "{report:#?}");
    assert!(!report.truncated);
}

#[test]
fn strict_parse_remains_fail_fast() {
    let source = "var first: = 1\nvar second: = 2\n";
    assert!(mojito::parse(source).is_err());
}

#[test]
fn function_type_return_nests() {
    // `def(Int) -> def(Int) -> Int` — the return type is itself a function type.
    let inner = function_type_of(&["Int"], *ident("Int"), false, false);
    assert_eq!(
        var_function_type("var c: def(Int) -> def(Int) -> Int = mk\n"),
        function_type_of(
            &["Int"],
            Expr::from(ExprKind::FunctionType(Box::new(inner))),
            false,
            false
        )
    );
}

#[test]
fn parses_function_typed_parameter() {
    // A function-typed parameter (with `thin`) parses.
    let stmts = parse("def apply(cb: def(Int) thin -> Int, x: Int) -> Int:\n    return x\n");
    let StmtKind::Def { params, .. } = &stmts[0].kind else {
        panic!("expected a def")
    };
    assert_eq!(
        function_type(&params[0].ty),
        function_type_of(&["Int"], *ident("Int"), true, false)
    );
    // A function-type bracket operand is an ordinary expression.
    let StmtKind::VarDecl { value, .. } = &parse("var xs = List[def(Int) -> Int]()\n")[0].kind
    else {
        panic!("expected a var declaration")
    };
    let ExprKind::Call { param_args, .. } = &value.kind else {
        panic!("expected a call, found {value:?}")
    };
    assert!(matches!(
        param_args.as_slice(),
        [ParamArg::Value(Expr {
            kind: ExprKind::FunctionType(_),
            ..
        })]
    ));
}

#[test]
fn parses_tstring_interpolations_into_subexprs() {
    assert_eq!(
        parse_expr("t\"n={n}, x={a + b}\""),
        Expr::from(ExprKind::TString {
            parts: vec![
                TStringPart::Literal("n=".into()),
                TStringPart::Expr(ident("n")),
                TStringPart::Literal(", x=".into()),
                TStringPart::Expr(bx(ExprKind::Infix(InfixOp::Add, ident("a"), ident("b")))),
            ],
            raw: false,
        })
    );
    // A raw t-string sets `raw`.
    assert_eq!(
        parse_expr("rt\"v={x}\""),
        Expr::from(ExprKind::TString {
            parts: vec![
                TStringPart::Literal("v=".into()),
                TStringPart::Expr(ident("x"))
            ],
            raw: true,
        })
    );
}

#[test]
fn concatenates_the_full_adjacent_string_family() {
    assert_eq!(
        parse_expr("'a' \"\"\"b\"\"\" r'c'"),
        Expr::from(ExprKind::Str("abc".into()))
    );
    assert_eq!(
        parse_expr("t\"answer: \" t\"{value}\" t\"!\""),
        Expr::from(ExprKind::TString {
            parts: vec![
                TStringPart::Literal("answer: ".into()),
                TStringPart::Expr(ident("value")),
                TStringPart::Literal("!".into()),
            ],
            raw: false,
        })
    );
    assert_eq!(
        parse_expr("(\"a\"\n \"b\")"),
        Expr::from(ExprKind::Str("ab".into()))
    );

    let statements = parse("var text = t\"a\"\n    t\"{value}\"\n");
    let StmtKind::VarDecl { value, .. } = &statements[0].kind else {
        panic!("expected a variable declaration");
    };
    assert_eq!(
        value,
        &Expr::from(ExprKind::TString {
            parts: vec![
                TStringPart::Literal("a".into()),
                TStringPart::Expr(ident("value")),
            ],
            raw: false,
        })
    );
}

#[test]
fn expr_and_stmt_nodes_carry_real_source_spans() {
    // Both `Expr` and `Stmt` are stamped with byte ranges that slice their exact
    // source text (spans are metadata — equality above ignores them, so this is
    // the only place they're asserted).
    let src = "var total: Int = 40 + 2\n";
    let stmts = parse(src);
    // The statement spans the whole `var ... = 40 + 2`.
    assert_eq!(
        &src[stmts[0].span.0..stmts[0].span.1],
        "var total: Int = 40 + 2"
    );
    // Its initializer expression spans just `40 + 2`.
    let StmtKind::VarDecl { value, .. } = &stmts[0].kind else {
        panic!("expected a var decl")
    };
    assert_eq!(&src[value.span.0..value.span.1], "40 + 2");

    // A second statement's span starts after the first (not at 0 / DUMMY_SPAN).
    let two = parse("pass\nreturn x\n");
    assert_eq!(
        &"pass\nreturn x\n"[two[1].span.0..two[1].span.1],
        "return x"
    );
    assert_ne!(two[1].span, (0, 0));
}

#[test]
fn keyword_subscripts_parse_on_value_and_type_bases_alike() {
    // `s[byte=i]` over a lowercase (value) base is a keyword subscript; a
    // named bracket over a capitalized type name stays compile-time
    // parameter application.
    let program = mojito::parse("x = buf[byte=1]\n").expect("parse");
    let StmtKind::Assign { value, .. } = &program[0].kind else {
        panic!("assign");
    };
    let ExprKind::MultiIndex { args, .. } = &value.kind else {
        panic!("expected keyword subscript, got {:?}", value.kind);
    };
    assert!(matches!(
        args.as_slice(),
        [mojito::ast::SubscriptArg::Keyword { name, .. }] if name == "byte"
    ));

    // A field chain rooted at a value is a value base too
    // (`self.p[unsafe_offset=i]`, `w.s[byte=i]`).
    let program = mojito::parse("x = self.p[unsafe_offset=1]\n").expect("parse");
    let StmtKind::Assign { value, .. } = &program[0].kind else {
        panic!("assign");
    };
    let ExprKind::MultiIndex { object, args } = &value.kind else {
        panic!("expected keyword subscript, got {:?}", value.kind);
    };
    assert!(matches!(object.kind, ExprKind::Member { .. }));
    assert!(matches!(
        args.as_slice(),
        [mojito::ast::SubscriptArg::Keyword { name, .. }] if name == "unsafe_offset"
    ));

    let program = mojito::parse("x = Origin[mut=True]\n").expect("parse");
    let StmtKind::Assign { value, .. } = &program[0].kind else {
        panic!("assign");
    };
    assert!(
        matches!(&value.kind, ExprKind::MultiIndex { object, args }
            if matches!(&object.kind, ExprKind::Identifier(name) if name == "Origin")
                && matches!(args.as_slice(),
                    [mojito::ast::SubscriptArg::Keyword { name, .. }] if name == "mut")),
        "a named bracket over a type name is a keyword subscript: {:?}",
        value.kind
    );
}

#[test]
fn origin_capability_cast_keeps_a_parameter_application() {
    // Upstream's capability cast `ImmOrigin(o)` is a compile-time Origin
    // value like `origin_of(x)`. The bracket is one operand, which the
    // checker classifies by what `V` denotes, as upstream's `SubscriptNode`.
    let program = mojito::parse("x = V[ImmOrigin(origin_of(y))]\n").expect("parse");
    let StmtKind::Assign { value, .. } = &program[0].kind else {
        panic!("assign");
    };
    let ExprKind::Index { object, index } = &value.kind else {
        panic!("expected Index, got {:?}", value.kind);
    };
    assert!(matches!(&object.kind, ExprKind::Identifier(name) if name == "V"));
    assert!(
        matches!(&index.kind, ExprKind::Call { name, .. } if name == "ImmOrigin"),
        "one ImmOrigin(...) operand: {index:?}"
    );
}

#[test]
fn normalizes_del_and_keeps_trait_spellings_at_parse_time() {
    // `__del__` is the pin's deprecated spelling of `__deinit__`, which the
    // parser normalizes. `ImplicitlyDeletable` is gone from the pin: the
    // parser keeps it verbatim and the checker rejects the unknown trait.
    let stmts = parse(
        "struct Res(Movable, ImplicitlyDeletable where False):\n    var id: Int\n    def __del__(deinit self):\n        pass\n",
    );
    let StmtKind::Struct {
        conforms,
        conformance_conditions,
        methods,
        ..
    } = &stmts[0].kind
    else {
        panic!("expected a struct");
    };
    assert_eq!(names(conforms), ["Movable", "ImplicitlyDeletable"]);
    assert_eq!(
        conformance_conditions[0].0.identifier(),
        Some("ImplicitlyDeletable")
    );
    assert_eq!(methods[0].name, "__deinit__");

    let stmts = parse("def consume[T: Movable & ImplicitlyDeletable](var value: T):\n    pass\n");
    let StmtKind::Def { type_params, .. } = &stmts[0].kind else {
        panic!("expected a def");
    };
    assert_eq!(
        type_params[0].bound_names().collect::<Vec<_>>(),
        vec!["Movable", "ImplicitlyDeletable"]
    );
}

/// The hidden definition synthesized for a lambda whose `lambda` keyword
/// starts at byte offset `start` (dummy spans; equality ignores them).
#[allow(clippy::too_many_arguments)]
fn lambda_expr(
    start: usize,
    type_params: Vec<TypeParam>,
    params: Vec<FnParam>,
    captures: Option<mojito::ast::CaptureList>,
    raises: bool,
    ret: Option<&str>,
    body: ExprKind,
) -> Expr {
    Expr::from(ExprKind::Lambda {
        def: Box::new(Stmt::from(StmtKind::Def {
            ret_reference: None,
            name: format!("$lambda${start}"),
            decorators: vec![],
            type_params,
            params,
            positional_only: None,
            keyword_only: None,
            captures,
            raises,
            raises_type: None,
            ret: ret.map(|name| *ident(name)),
            where_clauses: vec![],
            accesses: None,
            body: vec![Stmt::from(StmtKind::Return(Some(Expr::from(body))))],
        })),
    })
}

#[test]
fn parses_minimal_lambda() {
    // `lambda: None` — no parameters, no arguments, no captures, no return
    // type; the hidden def's body is `return None`.
    assert_eq!(
        parse_expr("lambda: None\n"),
        lambda_expr(0, vec![], vec![], None, false, None, ExprKind::None)
    );
}

#[test]
fn parses_fully_explicit_lambda() {
    // Every optional part present: lambda-owned parameter list, typed
    // argument, `raises`, capture list, and return type.
    assert_eq!(
        parse_expr("lambda [N: Int](x: Int) raises {imm y} -> Int: x\n"),
        lambda_expr(
            0,
            vec![TypeParam {
                value_type: None,
                name: "N".into(),
                bounds: vec![*ident("Int")],
                callable_bound: None,
                infer_only: false,
                keyword_only: false,
                default: None,
            }],
            vec![fnparam("x", "Int")],
            Some(mojito::ast::CaptureList {
                entries: vec![Capture {
                    name: "y".into(),
                    kind: CaptureKind::Imm,
                }],
                default: None,
            }),
            true,
            Some("Int"),
            ExprKind::Identifier("x".into()),
        )
    );
}

#[test]
fn parses_lambda_omission_forms() {
    // No argument list.
    assert_eq!(
        parse_expr("lambda -> Int: 42\n"),
        lambda_expr(
            0,
            vec![],
            vec![],
            None,
            false,
            Some("Int"),
            ExprKind::Int(42.into())
        )
    );
    // No return type (fixed `None` downstream, not inferred).
    assert_eq!(
        parse_expr("lambda (x: Int): x\n"),
        lambda_expr(
            0,
            vec![],
            vec![fnparam("x", "Int")],
            None,
            false,
            None,
            ExprKind::Identifier("x".into()),
        )
    );
    // Captures only.
    assert_eq!(
        parse_expr("lambda {mut lst}: lst\n"),
        lambda_expr(
            0,
            vec![],
            vec![],
            Some(mojito::ast::CaptureList {
                entries: vec![Capture {
                    name: "lst".into(),
                    kind: CaptureKind::Mut,
                }],
                default: None,
            }),
            false,
            None,
            ExprKind::Identifier("lst".into()),
        )
    );
    // Explicit empty capture list stays distinct from an omitted one.
    assert_eq!(
        parse_expr("lambda (x: Int) {} -> Int: x + 1\n"),
        lambda_expr(
            0,
            vec![],
            vec![fnparam("x", "Int")],
            Some(mojito::ast::CaptureList {
                entries: vec![],
                default: None,
            }),
            false,
            Some("Int"),
            ExprKind::Infix(InfixOp::Add, ident("x"), int(1)),
        )
    );
    // Trailing comma in the argument list.
    assert_eq!(
        parse_expr("lambda (x: Int,) -> Int: x\n"),
        lambda_expr(
            0,
            vec![],
            vec![fnparam("x", "Int")],
            None,
            false,
            Some("Int"),
            ExprKind::Identifier("x".into()),
        )
    );
}

#[test]
fn lambda_body_extends_through_ternary() {
    // The body is one expression at conditional level: a trailing ternary
    // belongs to the body.
    assert_eq!(
        parse_expr("lambda (x: Bool) -> Int: 1 if x else 2\n"),
        lambda_expr(
            0,
            vec![],
            vec![fnparam("x", "Bool")],
            None,
            false,
            Some("Int"),
            ExprKind::IfExpr {
                cond: ident("x"),
                then_branch: int(1),
                else_branch: int(2),
            },
        )
    );
}

#[test]
fn lambda_as_call_argument_stops_at_comma() {
    // `f(lambda: x, y)` passes a lambda and a second argument; the comma is
    // not part of the lambda body.
    assert_eq!(
        parse_expr("f(lambda: x, y)\n"),
        Expr::from(ExprKind::Call {
            name: "f".into(),
            param_args: vec![],
            args: vec![
                lambda_expr(
                    2,
                    vec![],
                    vec![],
                    None,
                    false,
                    None,
                    ExprKind::Identifier("x".into())
                ),
                Expr::from(ExprKind::Identifier("y".into())),
            ],
            kwargs: vec![],
        })
    );
}

#[test]
fn parses_nested_lambda_in_body() {
    // A lambda body may contain (and immediately invoke) another lambda.
    let expr = parse_expr("lambda (x: Int) -> Int: (lambda (y: Int) -> Int: y)(x)\n");
    let ExprKind::Lambda { def } = &expr.kind else {
        panic!("expected a lambda");
    };
    let StmtKind::Def { body, .. } = &def.kind else {
        panic!("expected the hidden def");
    };
    let StmtKind::Return(Some(value)) = &body[0].kind else {
        panic!("expected the synthesized return");
    };
    let ExprKind::Invoke { callee, args, .. } = &value.kind else {
        panic!("expected an invocation of the inner lambda, got {value:?}");
    };
    assert!(matches!(callee.kind, ExprKind::Lambda { .. }));
    assert_eq!(args[0], Expr::from(ExprKind::Identifier("x".into())));
}

#[test]
fn rejects_unparenthesized_lambda_arguments() {
    let mut parser = Parser::new(Lexer::new("var f = lambda x: x\n"));
    let err = parser
        .parse_program()
        .expect_err("unparenthesized lambda arguments must be rejected");
    assert!(
        format!("{err:?}").contains("lambda arguments must be parenthesized and typed"),
        "unexpected diagnostic: {err:?}"
    );
}

#[test]
fn rejects_lambda_without_body_colon() {
    let mut parser = Parser::new(Lexer::new("var f = lambda (x: Int) x\n"));
    let err = parser
        .parse_program()
        .expect_err("a lambda without ':' must be rejected");
    assert!(
        format!("{err:?}").contains("Expected ':' before the lambda body"),
        "unexpected diagnostic: {err:?}"
    );
}

#[test]
fn lambda_is_a_reserved_word() {
    // Upstream made `lambda` a keyword: it is no longer usable as a name.
    let mut parser = Parser::new(Lexer::new("def lambda():\n    pass\n"));
    parser
        .parse_program()
        .expect_err("'lambda' as a def name must be rejected");
    let mut parser = Parser::new(Lexer::new("var lambda = 1\n"));
    parser
        .parse_program()
        .expect_err("'lambda' as a var name must be rejected");
}

#[test]
fn pattern_matching_words_are_keywords_outside_member_names() {
    // `match` and `case` (with `class`, `del`, `yield`) are keywords at the
    // pin: a binding, parameter, or field cannot be named by one without
    // backticks, while a method or member still can.
    for source in [
        "var match = 1\n",
        "def f(case: Int):\n    pass\n",
        "struct S:\n    var match: Int\n",
    ] {
        let mut parser = Parser::new(Lexer::new(source));
        parser
            .parse_program()
            .expect_err("a keyword as a binding name must be rejected");
    }
    for source in [
        "var `match` = 1\n",
        "struct S:\n    def match(self):\n        pass\n    def case(self):\n        pass\n",
        "def main():\n    s.match()\n    print(s.case)\n",
    ] {
        let mut parser = Parser::new(Lexer::new(source));
        parser
            .parse_program()
            .unwrap_or_else(|err| panic!("{source:?} must parse: {err:?}"));
    }
}

#[test]
fn postfix_transfer_binds_tighter_than_infix_operators() {
    // `primary '^'` is a postfix sigil: `p + q^` transfers `q`, not the sum,
    // while a whitespace-separated `^` stays the bitwise-xor operator.
    assert_eq!(
        parse_expr("p + q^"),
        Expr::from(ExprKind::Infix(
            InfixOp::Add,
            ident("p"),
            bx(ExprKind::Transfer(ident("q")))
        ))
    );
    assert_eq!(
        parse_expr("a ^ b"),
        Expr::from(ExprKind::Infix(InfixOp::BitXor, ident("a"), ident("b")))
    );
    assert_eq!(
        parse_expr("p + q^ ^ r"),
        Expr::from(ExprKind::Infix(
            InfixOp::BitXor,
            bx(ExprKind::Infix(
                InfixOp::Add,
                ident("p"),
                bx(ExprKind::Transfer(ident("q")))
            )),
            ident("r")
        ))
    );
}

#[test]
fn postfix_transfer_abuts_a_closing_parenthesis() {
    // A parenthesized expression keeps its inner span, so the sigil abuts the
    // `)` token, not the operand: `(s)^` transfers `s`, `(a) ^ b` is xor.
    assert_eq!(
        parse_expr("(s)^"),
        Expr::from(ExprKind::Transfer(ident("s")))
    );
    assert_eq!(
        parse_expr("(a) ^ b"),
        Expr::from(ExprKind::Infix(InfixOp::BitXor, ident("a"), ident("b")))
    );
    assert!(matches!(
        parse_expr("(lambda {var t^} -> Int: t.id)^").kind,
        ExprKind::Transfer(inner) if matches!(inner.kind, ExprKind::Lambda { .. })
    ));
}

#[test]
fn parses_comptime_assert_as_its_own_statement() {
    // `comptime assert cond[, message]`: a parenthesized condition is an
    // ordinary parenthesized expression, so `assert(c, "m")` asserts a tuple.
    let body = |source: &str| match parse(source).remove(0).kind {
        StmtKind::Def { body, .. } => body,
        other => panic!("expected a def, got {other:?}"),
    };
    let asserts = body(
        "def f():\n    comptime assert n == 3, \"three\"\n    comptime assert (\n        n > 1\n    ), \"above\"\n    comptime assert (n > 1) and (n < 5)\n    comptime assert(True, \"tuple\")\n",
    );
    let shapes: Vec<_> = asserts
        .iter()
        .map(|stmt| match &stmt.kind {
            StmtKind::ComptimeAssert { cond, message } => (
                matches!(cond.kind, ExprKind::TupleLit(_)),
                message
                    .as_ref()
                    .map(|message| matches!(message.kind, ExprKind::Str(_))),
            ),
            other => panic!("expected a comptime assert, got {other:?}"),
        })
        .collect();
    assert_eq!(
        shapes,
        [
            (false, Some(true)),
            (false, Some(true)),
            (false, None),
            (true, None)
        ]
    );
}

#[test]
fn rejects_comptime_assert_outside_a_function() {
    // The pin: "'comptime assert' must be inside a function; move this into
    // a function body", at module scope and in a struct or trait body.
    for source in [
        "comptime assert True, \"m\"\n",
        "if True:\n    comptime assert True\n",
        "struct S:\n    comptime assert True, \"s\"\n",
        "trait T:\n    comptime assert True, \"t\"\n",
    ] {
        let error = mojito::parse(source).unwrap_err().to_string();
        assert!(
            error.contains("'comptime assert' must be inside a function"),
            "missing placement diagnostic for {source:?}: {error}"
        );
    }
}

#[test]
fn parses_assert_as_its_own_statement() {
    // `assert cond[, message]`, the statement upstream emits as a
    // `debug_assert` call: a parenthesized condition is an ordinary
    // parenthesized expression, so `assert(c, "m")` asserts a tuple.
    let body = |source: &str| match parse(source).remove(0).kind {
        StmtKind::Def { body, .. } => body,
        other => panic!("expected a def, got {other:?}"),
    };
    let asserts = body(
        "def f():\n    assert n == 3, \"three\"\n    assert (\n        n > 1\n    ), n\n    assert n > 1\n    assert(True, \"tuple\")\n",
    );
    let shapes: Vec<_> = asserts
        .iter()
        .map(|stmt| match &stmt.kind {
            StmtKind::Assert { cond, message } => (
                matches!(cond.kind, ExprKind::TupleLit(_)),
                message
                    .as_ref()
                    .map(|message| matches!(message.kind, ExprKind::Str(_))),
            ),
            other => panic!("expected an assert, got {other:?}"),
        })
        .collect();
    assert_eq!(
        shapes,
        [
            (false, Some(true)),
            (false, Some(false)),
            (false, None),
            (true, None)
        ]
    );
}

#[test]
fn rejects_assert_outside_a_function_and_as_a_name() {
    // The pin: "'assert' must be inside a function; move this into a
    // function body", at module scope and in a struct or trait body; and
    // `assert` is reserved, so it names no variable.
    for source in [
        "assert True, \"m\"\n",
        "if True:\n    assert True\n",
        "struct S:\n    assert True\n",
        "trait T:\n    assert True\n",
    ] {
        let error = mojito::parse(source).unwrap_err().to_string();
        assert!(
            error.contains("'assert' must be inside a function"),
            "missing placement diagnostic for {source:?}: {error}"
        );
    }
    assert!(mojito::parse("def f():\n    var assert = 1\n").is_err());
    assert!(mojito::parse("def f():\n    assert True, \"a\", \"b\"\n").is_err());
}

#[test]
fn parses_enum_and_union_cases_as_struct_declarations() {
    let statements = parse(
        "enum Color(Writable):\n    \"\"\"Doc.\"\"\"\n    case red, green\n    case blue\n\n    def m(self) -> Int:\n        return 1\n\nunion Token[T: AnyType](Copyable):\n    case eof()\n    case ident(String)\n    case span(Int, Self.T,)\n\nenum Empty:\n    pass\n",
    );
    let shapes = |statement: &Stmt| {
        let StmtKind::Struct {
            enum_cases: Some(cases),
            fields,
            ..
        } = &statement.kind
        else {
            panic!("expected an enum or union");
        };
        assert_eq!(fields.as_slice(), []);
        (
            cases.kind,
            cases
                .iter()
                .map(|case| (case.name.clone(), case.payload.len()))
                .collect::<Vec<_>>(),
        )
    };
    let owned = |pairs: &[(&str, usize)]| {
        pairs
            .iter()
            .map(|(name, len)| (name.to_string(), *len))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        shapes(&statements[0]),
        (
            SumKind::Enum,
            owned(&[("red", 0), ("green", 0), ("blue", 0)])
        )
    );
    assert_eq!(
        shapes(&statements[1]),
        (
            SumKind::Union,
            owned(&[("eof", 0), ("ident", 1), ("span", 2)])
        )
    );
    assert_eq!(shapes(&statements[2]), (SumKind::Enum, Vec::new()));
    assert!(matches!(
        &parse("struct S:\n    pass\n")[0].kind,
        StmtKind::Struct {
            enum_cases: None,
            ..
        }
    ));
}

#[test]
fn rejects_malformed_enum_and_union_declarations() {
    let main = "\ndef main():\n    pass\n";
    for (body, expected) in [
        (
            "case payload(Int)",
            "enum case 'payload' cannot carry a payload; declare a 'union' for cases with payloads",
        ),
        ("case empty()", "enum case 'empty' cannot carry a payload"),
        (
            "case typed: Int",
            "enum case must have the form 'case name' or 'case a, b, c'",
        ),
        ("case trailing junk", "enum case must have the form"),
        ("case listed,", "enum case must have the form"),
        ("case 1", "enum case must have the form"),
        (
            "@always_inline\n    case decorated",
            "'case' statement does not support decorators",
        ),
        ("var x: Int", "enums may not have additional stored state"),
        (
            "def f(self): ...",
            "enum methods must have a body; '...' is reserved",
        ),
        (
            "def f(self):\n        \"\"\"Doc.\"\"\"\n        ...",
            "enum methods must have a body",
        ),
    ] {
        let source = format!("enum E:\n    case a\n    {body}\n{main}");
        let error = mojito::parse(&source).unwrap_err().to_string();
        assert!(error.contains(expected), "{body:?}: {error}");
    }
    for (body, expected) in [
        (
            "case labeled(x: Int)",
            "labeled payloads in union cases are not supported",
        ),
        (
            "case keyword(Int, y=Int)",
            "labeled payloads in union cases are not supported",
        ),
        (
            "case bare",
            "union case 'bare' must declare its payload in parentheses; write 'case bare()' for an empty payload",
        ),
        (
            "case b(), c()",
            "union cases must be declared separately, one per 'case'",
        ),
        (
            "case typed: Int",
            "union case 'typed' must declare its payload in parentheses",
        ),
        (
            "case trailing(Int) junk",
            "union case must have the form 'case name(T, ...)'",
        ),
        (
            "case missing_comma(Int Int)",
            "union case must have the form",
        ),
        ("case 1", "union case must have the form"),
        ("var x: Int", "unions may not have additional stored state"),
    ] {
        let source = format!("union U:\n    case a()\n    {body}\n{main}");
        let error = mojito::parse(&source).unwrap_err().to_string();
        assert!(error.contains(expected), "{body:?}: {error}");
    }
    for (source, expected) in [
        (
            "struct S:\n    enum I:\n        case a\n",
            "nested enum not supported here",
        ),
        (
            "struct S:\n    union I:\n        case a()\n",
            "nested union not supported here",
        ),
        (
            "trait T:\n    enum I:\n        case a\n",
            "nested enum in a trait not supported here",
        ),
        (
            "def f():\n    enum I:\n        case a\n",
            "enum inside a function not supported here",
        ),
        (
            "def f():\n    union I:\n        case a()\n",
            "union inside a function not supported here",
        ),
        (
            "enum NoColon\n    case a\n",
            "expected ':' in enum definition",
        ),
        (
            "union NoColon\n    case a()\n",
            "expected ':' in union definition",
        ),
        (
            "@fieldwise_init\nenum E:\n    case a\n",
            "'@fieldwise_init' cannot be applied to an enum",
        ),
        (
            "@fieldwise_init\nunion U:\n    case a()\n",
            "'@fieldwise_init' cannot be applied to a union",
        ),
    ] {
        let error = mojito::parse(&format!("{source}{main}"))
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{source:?}: {error}");
    }
    // `enum` and `union` name a binding wherever they do not start a
    // declaration.
    parse(
        "def f(enum: Int, union: Int) -> Int:\n    var x = enum + union\n    union = x + 1\n    return union\n",
    );
    // `...` beside a real statement, and an `@unavailable` placeholder, are
    // bodies.
    parse(
        "enum E:\n    case a\n\n    def f(self):\n        ...\n        pass\n\n    @unavailable(\"use 'a'\")\n    def g(self):\n        ...\n",
    );
}

#[test]
fn struct_parameter_redefinition_is_rejected_in_its_scopes() {
    let header = "struct H[d: Int, *p: Int]:\n    def __init__(out self):\n        pass\n";
    for member in [
        "    var d: Int\n",
        "    comptime d = 1\n",
        "    def d(self):\n        pass\n",
        "    def f[d: Int](self):\n        pass\n",
        "    def f[*, p: Int](self):\n        pass\n",
        "    def f(self, d: Int):\n        pass\n",
        "    @staticmethod\n    def f(d: Int):\n        pass\n",
        "    def f(self):\n        var d = 2\n",
        "    def f(self):\n        comptime d = 2\n",
        "    def f(self):\n        ref d = self\n",
        "    def f(self):\n        def d():\n            pass\n",
        "    def f(self):\n        var (z, d) = (1, 2)\n",
    ] {
        let error = mojito::parse(&format!("{header}{member}"))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("invalid redefinition of '"),
            "{member:?}: {error}"
        );
    }
    // A nested block or nested `def` opens its own scope, and a struct's
    // associated members are not in its methods' parameter scope.
    parse(&format!(
        "{header}    comptime e = 1\n\n    def f[e: Int](self):\n        if True:\n            var d = 2\n        for d in range(2):\n            pass\n        def g[d: Int]():\n            pass\n"
    ));
}

#[test]
fn self_and_none_in_a_bracket_are_expressions() {
    // Upstream parses every bracket operand as an expression: `Self` is a
    // name, `Self.T` a member access on it, and `None` the `None` value.
    let self_member = || {
        ParamArg::Value(Expr::from(ExprKind::Member {
            object: bx(ExprKind::Identifier("Self".into())),
            field: "T".into(),
        }))
    };
    let parsed = parse(
        "struct S[T: AnyType]:\n    var xs: List[Self.T]\n\n    def f(self, ys: List[None]):\n        pass\n",
    );
    let StmtKind::Struct {
        fields, methods, ..
    } = &parsed[0].kind
    else {
        panic!("expected struct declaration")
    };
    assert_eq!(
        fields[0].ty.bracket_operands(),
        Some((&*ident("List"), vec![self_member()]))
    );
    assert_eq!(
        methods[0].params[0].ty,
        Expr::from(ExprKind::Index {
            object: ident("List"),
            index: bx(ExprKind::None),
        })
    );
    let call = parse_expr("pick[Self]()\n");
    assert!(
        matches!(&call.kind, ExprKind::Call { name, param_args, .. }
            if name == "pick"
                && param_args.as_slice()
                    == [ParamArg::Value(Expr::from(ExprKind::Identifier("Self".into())))]),
        "{call:?}"
    );
}

/// The parameter annotations and result of each method of the one struct
/// `source` declares.
fn method_signatures(source: &str) -> Vec<(Vec<Expr>, Option<Expr>)> {
    match parse(source).into_iter().next().map(|stmt| stmt.kind) {
        Some(StmtKind::Struct { methods, .. }) => methods
            .into_iter()
            .map(|method| {
                (
                    method.params.iter().map(|param| param.ty.clone()).collect(),
                    method.ret,
                )
            })
            .collect(),
        other => panic!("expected a struct, got {other:?}"),
    }
}

#[test]
fn annotation_atoms_parse_through_the_expression_grammar() {
    let self_t = || parse_expr("Self.T");
    let signatures = method_signatures(
        "struct S[T: AnyType, *Ts: AnyType]:\n    \
         def f(self, x: Self.T) -> Self:\n        pass\n    \
         def g(self) -> None:\n        pass\n    \
         def h(self, x: Self.T.Element):\n        pass\n    \
         def k(self, *args: *Self.Ts):\n        pass\n",
    );
    assert_eq!(
        signatures,
        vec![
            (vec![self_t()], Some(*ident("Self"))),
            (vec![], Some(Expr::from(ExprKind::None))),
            (vec![parse_expr("Self.T.Element")], None),
            (
                vec![Expr::from(ExprKind::Spread(bx(ExprKind::Member {
                    object: ident("Self"),
                    field: "Ts".into(),
                })))],
                None,
            ),
        ]
    );
}

#[test]
fn annotations_with_named_heads_and_projections_parse_as_expressions() {
    let statements = parse(
        "def f[k: M.A[1, 2]](x: tl[1], y: Self[0], z: type_of(v).T[0], w: M.A[1, 2][3]):\n    pass\n",
    );
    let StmtKind::Def {
        type_params,
        params,
        ..
    } = &statements[0].kind
    else {
        panic!("expected def");
    };
    assert_eq!(type_params[0].value_type, Some(parse_expr("M.A[1, 2]")));
    let annotations: Vec<_> = params.iter().map(|param| param.ty.clone()).collect();
    assert_eq!(
        annotations,
        ["tl[1]", "Self[0]", "type_of(v).T[0]", "M.A[1, 2][3]"].map(parse_expr)
    );
}

#[test]
fn an_applied_member_construction_in_an_annotation_keeps_its_source_spans() {
    let source = "def f():\n    var z: M.Of[Int]()[0] = 1\n";
    let statements = parse(source);
    let StmtKind::Def { body, .. } = &statements[0].kind else {
        panic!("expected def");
    };
    let StmtKind::VarDecl { ty: Some(ty), .. } = &body[0].kind else {
        panic!("expected an annotated var, got {:?}", body[0].kind);
    };
    let ExprKind::Index {
        object: construction,
        ..
    } = &ty.kind
    else {
        panic!("expected a projected var annotation, got {ty:?}");
    };
    let ExprKind::Invoke { callee, .. } = &construction.kind else {
        panic!("expected an applied-member construction");
    };
    let ExprKind::Member { object, .. } = &callee.kind else {
        panic!("expected a member callee");
    };
    let member_start = source.find("M.Of").expect("member spelled");
    assert_eq!(callee.span, (member_start, member_start + "M.Of".len()));
    assert_eq!(object.span, (member_start, member_start + 1));
}

#[test]
fn annotation_expressions_no_spelling_converts_are_their_expression() {
    for annotation in ["M.f()", "Pair[Int](1)(2)", "type_of(a, b)"] {
        let source = format!("def f(x: {annotation}):\n    pass\n");
        let statements = parse(&source);
        let StmtKind::Def { params, .. } = &statements[0].kind else {
            panic!("expected a def");
        };
        assert_eq!(params[0].ty, parse_expr(annotation), "{annotation}");
    }
}

#[test]
fn annotation_method_call_is_its_expression() {
    let statements = parse("struct S:\n    def f(self) -> Self.make():\n        pass\n");
    let StmtKind::Struct { methods, .. } = &statements[0].kind else {
        panic!("expected a struct");
    };
    assert_eq!(methods[0].ret, Some(parse_expr("Self.make()")));
}

// --- `guard` ---

#[test]
fn guard_keeps_its_continuation_as_siblings_and_marks_its_else() {
    let stmts = parse(
        "def f(p: Tuple[Int, Int], c: Bool) -> Int:\n    guard c else: return 0\n    guard case (0, v) = p else:\n        return -1\n    return v\n",
    );
    let StmtKind::Def { body, .. } = &stmts[0].kind else {
        panic!("expected a def");
    };
    assert_eq!(body.len(), 3);
    let StmtKind::Guard {
        comptime: false,
        cond: Condition::Expr(_),
        orelse,
    } = &body[0].kind
    else {
        panic!("expected a boolean guard");
    };
    assert!(matches!(orelse[0].kind, StmtKind::Return(Some(_))));
    assert!(matches!(
        &orelse[1].kind,
        StmtKind::Unreachable { fallthrough_error }
            if fallthrough_error == "guard 'else' block must not fall through"
    ));
    assert!(matches!(
        &body[1].kind,
        StmtKind::Guard {
            comptime: false,
            cond: Condition::Case { .. },
            ..
        }
    ));
    assert!(matches!(body[2].kind, StmtKind::Return(Some(_))));
}

#[test]
fn comptime_guard_nests_the_rest_of_its_block() {
    let stmts = parse(
        "def f[n: Int, p: Tuple[Int, Int]]() -> Int:\n    var x = 1\n    comptime guard n > 0 else:\n        return 0\n    x += 1\n    comptime guard case (0, v) = p else:\n        return -1\n    return x + v\n",
    );
    let StmtKind::Def { body, .. } = &stmts[0].kind else {
        panic!("expected a def");
    };
    assert_eq!(body.len(), 2);
    let StmtKind::ComptimeIf {
        branches,
        orelse: Some(orelse),
    } = &body[1].kind
    else {
        panic!("expected the boolean guard as a comptime if");
    };
    assert!(matches!(
        orelse.last().map(|s| &s.kind),
        Some(StmtKind::Unreachable { .. })
    ));
    let then = &branches[0].1;
    assert_eq!(then.len(), 2);
    let StmtKind::ComptimeMatch {
        cases,
        if_case: true,
        ..
    } = &then[1].kind
    else {
        panic!("expected the case guard as a comptime match");
    };
    assert!(matches!(cases[0].body[0].kind, StmtKind::Return(Some(_))));
    assert!(matches!(&cases[1].pattern.kind, MatchPatternKind::Wildcard));
}

#[test]
fn guard_rejects_what_the_pin_rejects_or_deprecates() {
    for (source, message) in [
        (
            "def f(c: Bool) -> Int:\n    __guard c else:\n        return 0\n    return 1\n",
            "'__guard' is deprecated; use 'guard'",
        ),
        (
            "def f(c: Bool, d: Bool) -> Int:\n    guard c; d else:\n        return 0\n    return 1\n",
            "semicolon-separated clauses in 'if' and 'guard' statements are deprecated",
        ),
        (
            "def f(c: Bool, d: Bool) -> Int:\n    if c: guard d else:\n        return 1\n    return 0\n",
            "'guard' statement must be on its own line",
        ),
        (
            "comptime N = 1\nguard N > 0 else:\n    pass\n",
            "'guard' must be contained in a function",
        ),
        (
            "comptime N = 1\ncomptime guard N > 0 else:\n    pass\n",
            "'comptime guard' must be contained in a function",
        ),
        (
            "def f():\n    var guard = 1\n",
            "Expected identifier after 'var'",
        ),
    ] {
        let error = mojito::parse(source).expect_err(source);
        assert!(error.to_string().contains(message), "{source}: {error}");
    }
}

#[test]
fn guard_may_name_a_method() {
    let stmts = parse(
        "struct S:\n    def guard(self) -> Int:\n        return 4\ndef main():\n    print(S().guard())\n",
    );
    let StmtKind::Struct { methods, .. } = &stmts[0].kind else {
        panic!("expected a struct");
    };
    assert_eq!(methods[0].name, "guard");
}
