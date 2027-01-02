mod module_ops;

use mojito::ast_type::AstType;
use mojito::checked::{CheckedOp, ImplicitOp};
use mojito::dialect::call_contract::reference_contracts;
use mojito::dialect::display::PrinterContext;
use mojito::dialect::kgen::declared_params::{DeclaredParam, DeclaredParams};
use mojito::dialect::kgen::param::boolean::read_binder;
use mojito::dialect::kgen::param::callable::FuncSymbolAttr;
use mojito::dialect::kgen::pog::{DeclExtra, OptionalBinder, PassingKind};
use mojito::dialect::kgen::types::GeneratorType;
use mojito::dialect::lit::origin::{
    PayloadSeg, PayloadTag, SelfOriginAttr, place_parts, places, root_and_path,
};
use mojito::dialect::lit::types::{OriginMutSlot, OriginSetType, OriginType, RefType, StructType};
use mojito::dialect::pliron::context::Context;
use mojito::dialect::registered_context;
use mojito::dialect::types::PayloadTyArg;
use mojito::{CheckedSource, Compiler, CompilerError, Lexer, Parser, TypeError, check, parse};
use mojito_dialect::kgen::param::ParamKey;

/// The prelude functions whose call makes a snippet link the library.
const LIBRARY_CALLS: &[&str] = &["print(", "len(", "range(", "abs(", "min(", "max(", "input("];

/// Parse `source` and run the type checker, returning its result.
fn check_source(source: &str) -> Result<(), TypeError> {
    // `print`, `len`, `range`, `abs`, `min`, `max`, and `input` are the
    // prelude's library functions, as upstream's are, a `Pointer`
    // construction is the bundled struct's initializer, and an
    // `Origin[mut=m]` bound names the bundled `Origin`, `List` is a bundled
    // struct, and a `ref self` binds an origin parameter, so a snippet that
    // spells one of these links the prelude.
    if LIBRARY_CALLS.iter().any(|call| source.contains(call))
        || source.contains("Pointer(")
        || source.contains("(to=")
        || source.contains("Origin[")
        || source.contains("List[")
        || source.contains("(ref self")
    {
        return check_with_std(source);
    }
    let program = Parser::new(Lexer::new(source))
        .parse_program()
        .expect("parse error");
    check(&program)
}

/// Type-check a program that is expected to pass.
fn ok(source: &str) {
    check_source(source).expect("expected the program to type-check");
}

/// Type-check a program that is expected to fail, returning the error.
fn err(source: &str) -> TypeError {
    check_source(source).expect_err("expected a type error")
}

/// Check `source` against the bundled standard library (so `String` and the
/// prelude resolve), through `Compiler::check_source`: against the cached
/// package's installed declaration interfaces, as upstream checks a module
/// against an imported package. Elaboration validates the source first, so a
/// type error it reports is the verdict.
fn check_with_std(source: &str) -> Result<(), TypeError> {
    checked_with_std(source).map(|_| ())
}

/// Like [`check_with_std`], returning the checked program with the context it
/// was checked in and its own elaborated statements.
fn checked_with_std(source: &str) -> Result<CheckedSource, TypeError> {
    checked_source_with_std(source, "checker_test.mojo")
}

/// Like [`checked_with_std`], linking `source` as `file`.
fn checked_source_with_std(source: &str, file: &str) -> Result<CheckedSource, TypeError> {
    match Compiler::default()
        .with_snippet_module_scope()
        .check_source(source, std::path::Path::new(file))
    {
        Ok(checked) => Ok(checked),
        Err(
            CompilerError::Type(error)
            | CompilerError::Comptime(mojito::ComptimeError::Type(error)),
        ) => Err(error),
        Err(CompilerError::Module(error)) => panic!("link error: {error}"),
        Err(CompilerError::Comptime(error)) => panic!("elaborate: {error}"),
        Err(error) => panic!("check: {error}"),
    }
}

/// A parameter a declaration declares, as a test reads it.
#[derive(Debug)]
struct Declared {
    id: (String, u64),
    name: String,
    decl: DeclExtra,
    /// An origin parameter's mutability; `None` for any other.
    mutability: Option<DeclaredMutability>,
    infer_only: bool,
    /// Whether an application binds it by position.
    is_argument: bool,
    /// Whether an origin parameter beside it is as mutable as it says.
    is_mutability: bool,
}

/// What decides an origin parameter's mutability.
#[derive(Clone, Debug, PartialEq, Eq)]
enum DeclaredMutability {
    Fixed(bool),
    /// The `mut=` parameter with this identity.
    Binder((String, u64)),
    /// An `OriginSet` parameter has none.
    Set,
}

impl Declared {
    fn new(ctx: &Context, param: &DeclaredParam<'_>) -> Self {
        let input = AstType(param.input);
        let mutability = param.is_origin().then(|| {
            if input.isa::<OriginSetType>(ctx) {
                return DeclaredMutability::Set;
            }
            let ty = input.dyn_cast::<OriginType>(ctx).expect("an origin's type");
            match &ty.0 {
                OriginMutSlot::Known(mutable) => DeclaredMutability::Fixed(*mutable),
                OriginMutSlot::Expr(read) => {
                    let binder = read_binder(ctx, *read).expect("a `mut=` parameter");
                    DeclaredMutability::Binder((binder.owner.clone(), binder.slot))
                }
            }
        });
        let (owner, slot) = param.id();
        Self {
            id: (owner.to_string(), slot),
            name: param.pog.name.clone(),
            decl: param.decl.clone(),
            mutability,
            infer_only: param.pog.passing == PassingKind::Inferred,
            is_argument: param.is_argument(),
            is_mutability: param.is_mutability,
        }
    }

    const fn slot(&self) -> u64 {
        self.id.1
    }
}

/// The parameters the declaration at `site` declares.
fn declared_params(checked: &CheckedSource, site: &mojito::checked::GenericSite) -> Vec<Declared> {
    let ctx = checked.context();
    let list = (checked.checked().generic_parameters_at(site))
        .unwrap_or_else(|| panic!("{site:?} declares a list"));
    let generator = (list.dyn_cast::<GeneratorType>(ctx)).expect("a list is a generator");
    DeclaredParams::new(ctx, &generator)
        .params()
        .iter()
        .map(|param| Declared::new(ctx, param))
        .collect()
}

/// The names of the parameters of `decls` an application binds by position.
fn argument_names(decls: &[Declared]) -> Vec<&str> {
    decls
        .iter()
        .filter(|decl| decl.is_argument)
        .map(|decl| decl.name.as_str())
        .collect()
}

/// `ty` as a diagnostic spells it.
fn spelled(ctx: &Context, ty: AstType) -> String {
    ty.display(PrinterContext::new(ctx)).to_string()
}

/// Whether `argument` is a parameter expression that did not fold.
fn is_symbolic(ctx: &Context, argument: &PayloadTyArg) -> bool {
    matches!(argument, PayloadTyArg::Val(_)) && argument.as_constant(ctx).is_none()
}

/// The callable the check resolved each node of `checked` to, by the
/// occurrence the node was checked at: the target of the callee its op
/// applies.
fn resolved_callables(
    checked: &mojito::checked::CheckedProgram,
) -> std::collections::HashMap<mojito::SourceSpan, String> {
    checked
        .expressions()
        .iter()
        .filter_map(|node| {
            let target = node.op.callee()?.target.clone()?;
            Some((node.location(), target))
        })
        .collect()
}

/// Whether `source`, a checked node's module path, is the bundled library's:
/// against the cached package a program holds no library node, but a run
/// that checks the library from source (no package, or
/// `MOJITO_STD_PACKAGE=0`) holds them, and a test reads only its own.
fn from_library(source: Option<&str>) -> bool {
    source.is_some_and(|source| source.contains("/stdlib/std/"))
}

/// The expressions `checked` holds outside the bundled library.
fn own_expressions(
    checked: &mojito::checked::CheckedProgram,
) -> impl Iterator<Item = &mojito::checked::CheckedExpr> {
    checked
        .expressions()
        .iter()
        .filter(|expression| !from_library(expression.source.as_deref()))
}

/// Assert that each occurrence of source syntax in `checked`, the library's
/// included when the program holds it, built one node. An implicit operation's
/// node, and a lifted constant's, is at its operand's occurrence.
fn assert_one_node_per_occurrence(checked: &mojito::checked::CheckedProgram) {
    let mut locations = std::collections::HashSet::new();
    let duplicates: Vec<_> = checked
        .expressions()
        .iter()
        .filter(|expression| {
            !matches!(
                expression.op,
                CheckedOp::Implicit { .. }
                    | CheckedOp::ParamConstant {
                        lifted: Some(_),
                        ..
                    }
            )
        })
        .filter(|expression| !locations.insert(expression.location()))
        .map(|expression| (expression.location(), &expression.op))
        .collect();
    assert!(
        duplicates.is_empty(),
        "one checked syntax occurrence must build exactly one node: {duplicates:#?}"
    );
}

/// The name the statement `op` declares, as upstream's symbol op names
/// itself.
fn declared_name(op: &mojito::checked::CheckedStmtOp) -> Option<&str> {
    use mojito::checked::CheckedStmtOp;
    match op {
        CheckedStmtOp::Def(def) => Some(&def.name),
        CheckedStmtOp::Struct(declaration) => Some(&declaration.name),
        CheckedStmtOp::Trait(declaration) => Some(&declaration.name),
        CheckedStmtOp::VarDecl { name, .. }
        | CheckedStmtOp::RefDecl { name, .. }
        | CheckedStmtOp::Comptime { name, .. }
        | CheckedStmtOp::For { var: name, .. }
        | CheckedStmtOp::ComptimeFor { var: name, .. } => Some(name),
        CheckedStmtOp::Try { handlers, .. } => {
            handlers.iter().find_map(|handler| handler.name.as_deref())
        }
        _ => None,
    }
}

/// The statement nodes outside the bundled library that declare `name`, in
/// order: the program's symbols named `name`, found by walking its ops as
/// upstream's `SymbolTable` is built.
fn own_declaring<'c>(
    checked: &'c mojito::checked::CheckedProgram,
    name: &str,
) -> Vec<&'c mojito::checked::CheckedStmt> {
    checked
        .tables()
        .statements
        .iter()
        .filter(|node| {
            !from_library(node.module.as_deref()) && declared_name(&node.op) == Some(name)
        })
        .collect()
}

/// The methods of the program's own calls whose receiver is a copy of a
/// place ([`ImplicitOp::Copy`]) under the consumption a `deinit` or `var`
/// receiver makes of it ([`ImplicitOp::Consume`]).
fn copied_consumed_receivers(checked: &mojito::checked::CheckedProgram) -> Vec<&str> {
    let tables = checked.tables();
    let operand = |expression: &mojito::checked::CheckedExpr| match expression.op {
        CheckedOp::Implicit {
            op: ImplicitOp::Consume { .. },
            operand,
        } => tables.expression(operand),
        _ => None,
    };
    own_expressions(checked)
        .filter_map(|expression| match &expression.op {
            CheckedOp::MethodCall { object, method, .. }
            | CheckedOp::Member {
                object,
                field: method,
                ..
            } => Some((method.as_str(), tables.expression(*object)?)),
            _ => None,
        })
        .filter(|(_, object)| {
            operand(object).is_some_and(|copied| {
                matches!(
                    copied.op,
                    CheckedOp::Implicit {
                        op: ImplicitOp::Copy,
                        ..
                    }
                )
            })
        })
        .map(|(method, _)| method)
        .collect()
}

/// Like [`ok`], with the standard library linked.
fn ok_std(source: &str) {
    check_with_std(source).expect("expected the program to type-check");
}

/// Like [`err`], with the standard library linked.
fn err_std(source: &str) -> TypeError {
    check_with_std(source).expect_err("expected a type error")
}

// --- Programs that should type-check ---

#[test]
fn accepts_well_typed_declarations() {
    ok_std(
        "var a: Int = 1 + 2 * 3\nvar ok: Bool = 1 < 2 and not False\nvar s: String = \"a\" + \"b\"\n",
    );
}

#[test]
fn accepts_functions_and_calls() {
    ok_std("def add(x: Int, y: Int) -> Int:\n    return x + y\n\nvar s: Int = add(3, 4)\n");
}

#[test]
fn reserved_function_words_remain_valid_for_methods() {
    ok(
        "@fieldwise_init\nstruct Methods:\n    def class(self):\n        pass\n    def match(self):\n        pass\n    def yield(self):\n        pass\n    def case(self):\n        pass\n\ndef main():\n    var m = Methods()\n    m.match()\n    m.case()\n",
    );
}

#[test]
fn accepts_a_named_out_result_as_the_function_return() {
    ok_std(
        "def doubled(value: Int, out result: Int):\n    result = value * 2\n\ndef main():\n    var answer: Int = doubled(21)\n",
    );
}

#[test]
fn rejects_an_uninitialized_named_out_result() {
    assert_eq!(
        err("def missing(out result: Int):\n    pass\n"),
        TypeError::MissingReturn("missing".into())
    );
}

/// The pin checks such a body against its clause, which Mojito does not
/// yet (roadmap R3686), so accepting one would accept what the pin rejects.
#[test]
fn a_programs_function_may_not_refine_the_origins_it_accesses_yet() {
    for source in [
        "def f(mut x: Int) __accesses(imm x):\n    x = 1\n",
        "struct S:\n    var a: Int\n    def m(mut self) __accesses(none self.a): ...\n",
        "trait T:\n    def m(mut self, mut x: Int) __accesses(imm x): ...\n",
        "trait T:\n    def m(self) __accesses(\"__unsafe_nested_origins_read_none\"): ...\n",
    ] {
        let error = check_with_std(source).expect_err("the clause is not supported");
        assert!(
            matches!(&error, TypeError::Unsupported(message) if message.contains("not supported yet")),
            "{source}: {error}"
        );
    }
    check_with_std(
        "def f(x: Int) -> Int __accesses(\"__unsafe_nested_origins_read_only\"):\n    return x\n",
    )
    .expect("a string access set is a promise the pin does not check either");
}

#[test]
fn accepts_recursion() {
    ok("def f(n: Int) -> Int:\n    return f(n)\n\nvar x: Int = f(0)\n");
}

#[test]
fn accepts_lexical_capture_downward_funarg() {
    ok_std(
        "def adder(n: Int) -> Int:\n    def add_n(x: Int) {n} -> Int:\n        return x + n\n    return add_n(100)\n\nvar c: Int = adder(42)\n",
    );
}

#[test]
fn checked_declarations_preserve_shadowed_function_and_unused_capture_identities() {
    let source = "def main():\n    var values: List[Int] = [40]\n    var marker = 1\n    if True:\n        def choose() -> Int:\n            return 1\n        print(choose())\n    if True:\n        def choose(x: Int) -> Int:\n            return x\n        print(choose(42))\n    def inspect() {var marker}:\n        pass\n    def take() {var values^}:\n        pass\n";
    let program = checked_with_std(source).expect("check");
    let (ctx, checked) = (program.context(), program.checked());

    let choices = own_declaring(checked, "choose");
    assert_eq!(choices.len(), 2);
    assert_ne!(choices[0].id, choices[1].id);
    assert_ne!(choices[0].binding, choices[1].binding);

    let call_bindings: Vec<_> = own_expressions(checked)
        .filter_map(|expression| match &expression.op {
            mojito::checked::CheckedOp::Call { name, .. } if name == "choose" => expression.binding,
            _ => None,
        })
        .collect();
    assert_eq!(call_bindings.len(), 2);
    assert_ne!(call_bindings[0], call_bindings[1]);

    let values = own_declaring(checked, "values")[0]
        .binding
        .expect("values binding");
    let def_named = |name: &str| {
        checked
            .tables()
            .statements
            .iter()
            .find_map(|node| match &node.op {
                mojito::checked::CheckedStmtOp::Def(def)
                    if def.name == name && !from_library(node.module.as_deref()) =>
                {
                    Some(def)
                }
                _ => None,
            })
            .expect("nested def")
    };
    let take = def_named("take");
    assert!(matches!(
        take.captures.as_slice(),
        [capture]
            if capture.binding == values
                && capture.kind == mojito::ast::CaptureKind::Move
    ));
    let element = take.captures[0].ty.list_element(ctx);
    assert!(element.is_some_and(|element| element.is_int(ctx)));
    let marker = own_declaring(checked, "marker")[0]
        .binding
        .expect("marker binding");
    let inspect = def_named("inspect");
    assert!(matches!(
        inspect.captures.as_slice(),
        [capture]
            if capture.binding == marker
                && capture.kind == mojito::ast::CaptureKind::Copy
    ));
    assert!(inspect.captures[0].ty.is_int(ctx));
}

#[test]
fn checked_boundary_keys_template_source_provenance_by_occurrence() {
    let source = "def outer[*Ts: ImplicitlyCopyable & Writable & Deinitable](*args: *Ts):\n    comptime for i in range(Ts.length):\n        if True:\n            var x = args[i]\n            def show() {x}:\n                print(x)\n            show()\n\ndef main():\n    outer(1, True)\n";
    let program = checked_source_with_std(source, "provenance.mojo").expect("check");
    let checked = program.checked();
    // The check types the template once: its `comptime for` stays in the body
    // for the elaborator to unroll, so its `x` is one declaration and no
    // instance of `outer` is declared above the elaborator.
    assert!(
        checked
            .tables()
            .statements
            .iter()
            .filter_map(|node| declared_name(&node.op))
            .all(|name| !name.starts_with("outer$"))
    );
    let template = match &own_declaring(checked, "outer")
        .first()
        .expect("outer's template")
        .op
    {
        mojito::checked::CheckedStmtOp::Def(def) => def,
        op => panic!("outer declares {op:?}"),
    };
    let mut xs = 0;
    checked.tables().walk(&template.body, &mut |node| {
        if let mojito::checked::Walked::Statement(statement) = node
            && declared_name(&statement.op) == Some("x")
        {
            xs += 1;
        }
        mojito::checked::WalkResult::Advance
    });
    assert_eq!(xs, 1);

    assert_one_node_per_occurrence(checked);
}

#[test]
fn a_case_patterns_value_is_one_checked_node() {
    let source = "def classify(x: Int, y: Optional[Int]) -> Int:\n    match x:\n        case 101 | 102:\n            return 10\n        case == Int(107):\n            return 20\n        case _:\n            pass\n    if case .some(103) = y:\n        return 30\n    while case (104, _) = (x, x):\n        return 40\n    guard case 105 = x else:\n        return 50\n    return 60\n\ndef width[n: Int]() -> Int:\n    comptime match n:\n        case 108:\n            return 1\n        case 116 | 132:\n            return 2\n        case _:\n            return 3\n\ndef main():\n    print(classify(1, 2), width[9](), width[64]())\n";
    let program = checked_source_with_std(source, "pattern_values.mojo").expect("check");
    let checked = program.checked();
    assert_one_node_per_occurrence(checked);
    for value in [101, 102, 103, 104, 105, 108, 116, 132] {
        let spelled = own_expressions(checked)
            .filter(|expression| {
                matches!(&expression.op, CheckedOp::Int(literal) if literal.to_string() == value.to_string())
            })
            .count();
        assert_eq!(spelled, 1, "{value} is one operand of one test");
    }
}

#[test]
fn a_called_fields_read_is_a_node_beside_its_call() {
    let source = "struct Holder[F: def(Int) -> Int](Movable):\n    var callback: Self.F\n\n    def __init__(out self, var callback: Self.F):\n        self.callback = callback^\n\n    def apply(self, x: Int) -> Int:\n        return self.callback(x)\n\ndef twice(x: Int) -> Int:\n    return 2 * x\n\ndef main():\n    print(Holder(twice).apply(4))\n";
    let program = checked_source_with_std(source, "called_field.mojo").expect("check");
    let checked = program.checked();
    assert!(own_expressions(checked).any(|node| matches!(node.op, CheckedOp::Invoke { .. })));
    assert_one_node_per_occurrence(checked);
}

#[test]
fn type_member_construction_spells_its_alias_under_the_call_identity() {
    let source = "def seed() -> Int:\n    return 3\n\nstruct Holder[v: Int = seed(), //](TrivialRegisterPassable):\n    var _d: Int\n\n    def __init__(out self):\n        self._d = 0\n\n    comptime current = Holder[v=seed()]\n\n    def get(self) -> Int:\n        return Self.v\n\ndef main():\n    print(Holder.current().get())\n    print(Holder.current().get())\n";
    let program = checked_source_with_std(source, "alias_construction.mojo").expect("check");
    let checked = program.checked();
    assert_one_node_per_occurrence(checked);
}

#[test]
fn occurrence_keys_preserve_public_lookup_from_unique_input_syntax() {
    let checked = checked_source_with_std(
        "def pick(value: Int) -> Int:\n    return value\ndef pick(value: StringLiteral) -> Int:\n    return 0\ndef main():\n    print(pick(1))\n",
        "occurrence.mojo",
    )
    .expect("check");
    let body = checked
        .statements()
        .iter()
        .find_map(|statement| match &statement.kind {
            mojito::ast::StmtKind::Def { name, body, .. } if name == "main" => Some(body),
            _ => None,
        })
        .expect("expected main");
    let call = match &body[0].kind {
        mojito::ast::StmtKind::Expr(expression) => match &expression.kind {
            mojito::ast::ExprKind::Call { args, .. } => &args[0],
            _ => panic!("expected print call"),
        },
        _ => panic!("expected expression statement"),
    };
    assert_eq!(
        resolved_callables(checked.checked()).get(&call.source_span()),
        Some(&"pick$ov$Int".to_string())
    );
}

#[test]
fn an_unpacked_pack_reads_and_captures_its_binding() {
    let source = "def count[*Ts: Writable](*args: *Ts) -> Int:\n    return args.__len__()\n\ndef outer[*Ts: Writable](*args: *Ts) -> Int:\n    def held() {imm} -> Int:\n        return count(*args) + count(0, *args)\n    return held()\n\ndef main():\n    print(outer(1))\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    let held = checked
        .tables()
        .statements
        .iter()
        .find_map(|node| match &node.op {
            mojito::checked::CheckedStmtOp::Def(def) if def.name == "held" => Some(def),
            _ => None,
        })
        .expect("nested def");
    let [capture] = held.captures.as_slice() else {
        panic!("`held` captures `args` alone: {:?}", held.captures);
    };
    let reads: Vec<_> = own_expressions(checked)
        .filter_map(|expression| match &expression.op {
            mojito::checked::CheckedOp::Spread(operand) => {
                Some(checked.expression(*operand).expect("a spread operand"))
            }
            _ => None,
        })
        .collect();
    assert_eq!(reads.len(), 2);
    assert!(
        reads
            .iter()
            .all(|read| read.binding == Some(capture.binding))
    );

    let uncaptured = source.replace("{imm} ", "");
    assert!(matches!(
        checked_with_std(&uncaptured),
        Err(error) if error.to_string().contains("capture convention of the captured value args")
    ));
}

#[test]
fn a_move_capture_takes_what_its_binding_gives_up() {
    let read_only = [
        "def f(s: String):\n    def h() {s^}:\n        pass\n",
        "def f(n: Int):\n    def h() {n^}:\n        pass\n",
        "def f(xs: List[String]):\n    for x in xs:\n        def h() {x^}:\n            pass\n",
        "def f[*Ts: Writable](*args: *Ts):\n    def h() {args^}:\n        pass\n",
        "def f(var s: String):\n    def g() {imm s}:\n        def h() {s^}:\n            pass\n",
    ];
    for source in read_only {
        let error = err_std(source).to_string();
        assert!(error.contains("because the value is read only"), "{error}");
    }
    let indirect = [
        "def f(mut xs: List[String]):\n    for ref x in xs:\n        def h() {x^}:\n            pass\n",
        "def f(var s: String):\n    def g() {mut s}:\n        def h() {s^}:\n            pass\n",
    ];
    for source in indirect {
        assert_eq!(err_std(source), TypeError::IndirectTransfer, "{source}");
    }
    ok_std("def f(var s: String):\n    def h() {s^}:\n        pass\n");
    ok_std(
        "def f():\n    for i in range(2):\n        def h() {i^} -> Int:\n            return i\n        print(h())\n",
    );
    // A trivial register value is copied through a reference.
    ok_std(
        "def f(mut xs: List[Int]):\n    for ref x in xs:\n        def h() {x^}:\n            pass\n",
    );
}

#[test]
fn copied_capture_requires_implicit_copy_capability() {
    let explicit = err(
        "@fieldwise_init\nstruct Item:\n    var value: Int\n\ndef main():\n    var item = Item(42)\n    def read() {var item} -> Int:\n        return item.value\n    print(read())\n",
    );
    assert!(matches!(
        explicit,
        TypeError::TraitNotSatisfied { trait_name, .. }
            if trait_name == "ImplicitlyCopyable"
    ));

    let defaulted = err(
        "@fieldwise_init\nstruct Item:\n    var value: Int\n\ndef main():\n    var item = Item(42)\n    def read() {var} -> Int:\n        return item.value\n    print(read())\n",
    );
    assert!(matches!(
        defaulted,
        TypeError::TraitNotSatisfied { trait_name, .. }
            if trait_name == "ImplicitlyCopyable"
    ));
}

#[test]
fn nominal_callable_rejects_a_value_result_for_a_reference_result_contract() {
    let error = err(
        "struct Bad(def[origin: Origin[mut=True]](ref[origin] Int) -> ref[origin] Int):\n    def __call__[origin: Origin[mut=True]](self, ref[origin] value: Int, /) -> Int:\n        return value\n",
    );
    assert!(matches!(error, TypeError::TraitMethodMismatch { .. }));
}

#[test]
fn nominal_callable_selects_the_contract_matching_same_arity_overload() {
    let source = "@fieldwise_init\nstruct Choose(def(Int) -> Int):\n    def __call__(self, value: Bool) -> Int:\n        return 0\n\n    def __call__(self, value: Int) -> Int:\n        return value + 1\n\ndef invoke[F: def(Int) -> Int](callback: F) -> Int:\n    return callback(41)\n\ndef increment(value: Int) -> Int:\n    return value + 1\n\ndef main():\n    print(Choose()(41))\n    print(invoke(increment))\n";
    let program = checked_with_std(source).expect("check overloaded nominal callable");
    let checked = program.checked();
    let targets = resolved_callables(checked);
    assert!(
        targets
            .values()
            .any(|target| target == "Choose.__call__$ov$Int"),
        "the concrete callable target must retain the selected Int overload"
    );
    assert!(
        targets
            .values()
            .any(|target| target == "__trait_dispatch.__call__$ov$Int"),
        "the def-typed parameter call must retain its contract signature"
    );
}

#[test]
fn nominal_callable_rejects_when_no_same_arity_overload_matches_the_contract() {
    let error = err_std(
        "struct Bad(def(String) -> Int):\n    def __call__(self, value: Bool) -> Int:\n        return 0\n\n    def __call__(self, value: Int) -> Int:\n        return value\n",
    );
    assert!(matches!(error, TypeError::TraitMethodMismatch { .. }));
}

#[test]
fn nominal_callable_struct_is_not_a_def_typed_value() {
    let error = err_std(
        "@fieldwise_init\nstruct Scale(def(Int) -> Int):\n    var factor: Int\n    def __call__(self, value: Int) -> Int:\n        return value * self.factor\n\ndef apply(callback: def(Int) -> Int, value: Int) -> Int:\n    return value\n\ndef main():\n    print(apply(Scale(3), 14))\n",
    );
    assert!(
        error
            .to_string()
            .contains("expected def(Int) -> Int, found Scale"),
        "{error}"
    );
}

#[test]
fn nominal_callable_rejects_a_reference_result_from_the_wrong_parameter() {
    let error = err(
        "struct Bad(def[left: Origin[mut=True], right: Origin[mut=True]](ref[left] Int, ref[right] Int) -> ref[left] Int):\n    def __call__[left: Origin[mut=True], right: Origin[mut=True]](self, ref[left] first: Int, ref[right] second: Int, /) -> ref[right] Int:\n        return second\n",
    );
    assert!(matches!(error, TypeError::TraitMethodMismatch { .. }));
}

#[test]
fn nominal_callable_accepts_alpha_equivalent_mutability_binders() {
    ok(
        "struct Good(def[is_mutable: Bool, origin: Origin[mut=is_mutable], //](ref[origin] Int) -> ref[origin] Int):\n    def __call__[mutable: Bool, other: Origin[mut=mutable], //](self, ref[other] value: Int, /) -> ref[other] Int:\n        return value\n",
    );
}

#[test]
fn nominal_callable_generic_contract_requires_matching_value_binders() {
    ok(
        "struct Good(def[n: Int](Int) -> Int):\n    def __call__[k: Int](self, value: Int) -> Int:\n        return value\n",
    );
    let unbound = err(
        "struct Bad(def[n: Int](Int) -> Int):\n    def __call__(self, value: Int) -> Int:\n        return value\n",
    );
    assert!(matches!(unbound, TypeError::TraitMethodMismatch { .. }));
    let retyped = err(
        "struct Bad(def[n: Int](Int) -> Int):\n    def __call__[n: Bool](self, value: Int) -> Int:\n        return value\n",
    );
    assert!(matches!(retyped, TypeError::TraitMethodMismatch { .. }));
}

#[test]
fn nominal_callable_rejects_a_reference_mutability_mismatch() {
    let error = err(
        "struct Bad(def[origin: Origin[mut=True]](ref[origin] Int) -> None):\n    def __call__[origin: Origin[mut=False]](self, ref[origin] value: Int, /):\n        print(value)\n",
    );
    assert!(matches!(error, TypeError::TraitMethodMismatch { .. }));
}

#[test]
fn nominal_callable_origin_unions_ignore_projected_member_order() {
    ok_std(
        "@fieldwise_init\nstruct Pair:\n    var left: Int\n    var right: Int\n\nstruct Good(def(ref first: Pair, ref second: Pair) -> ref[origin_of(first.left), origin_of(second.left)] Int):\n    def __call__(self, ref a: Pair, ref b: Pair, /) -> ref[origin_of(b.left), origin_of(a.left)] Int:\n        return a.left\n",
    );
}

#[test]
fn accepts_shadowing_across_scopes() {
    ok("var x: Int = 1\ndef shadow() -> Int:\n    var x: Int = 99\n    return x\n");
}

#[test]
fn accepts_omitted_return_type_as_none() {
    ok("def noop(x: Int):\n    return\n\nnoop(1)\n");
}

// --- Annotation enforcement ---

#[test]
fn rejects_var_init_type_mismatch() {
    let e = err("var x: Int = True\n");
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn rejects_wrong_argument_type() {
    let e = err("def f(x: Int) -> Int:\n    return x\n\nvar y: Int = f(True)\n");
    match e {
        TypeError::TypeMismatch {
            expected, found, ..
        } => {
            assert_eq!(expected, "Int");
            assert_eq!(found, "Bool");
        }
        other => panic!("expected a type mismatch, got {other:?}"),
    }
}

#[test]
fn rejects_wrong_return_type() {
    let e = err("def f() -> Int:\n    return True\n");
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn rejects_arity_mismatch() {
    let e = err("def f(x: Int) -> Int:\n    return x\n\nvar y: Int = f(1, 2)\n");
    assert_eq!(
        e,
        TypeError::ArityMismatch {
            name: "f".into(),
            expected: 1,
            got: 2
        }
    );
}

// --- Errors that used to surface only at runtime ---

#[test]
fn rejects_operand_type_mismatch() {
    let e = err("var x: Int = 1 + True\n");
    assert!(matches!(e, TypeError::BadOperator { .. }), "got {e:?}");
}

#[test]
fn rejects_ordering_on_strings() {
    let e = err("var x: Bool = \"a\" < \"b\"\n");
    assert!(matches!(e, TypeError::BadOperator { .. }), "got {e:?}");
}

#[test]
fn rejects_cross_type_equality() {
    let e = err("var x: Bool = 1 == True\n");
    assert!(matches!(e, TypeError::BadOperator { .. }), "got {e:?}");
}

#[test]
fn rejects_undefined_variable() {
    let e = err("var x: Int = y\n");
    assert_eq!(e, TypeError::UndefinedVariable("y".into()));
    let e = err("def bad() -> Int:\n    return missing\n");
    assert_eq!(e, TypeError::UndefinedVariable("missing".into()));
}

#[test]
fn rejects_calling_a_non_function() {
    let e = err("var x: Int = 1\nx(2)\n");
    assert!(matches!(e, TypeError::NotCallable { .. }), "got {e:?}");
}

#[test]
fn rejects_escaping_closure() {
    let e =
        err("def make() -> Int:\n    def helper() -> Int:\n        return 1\n    return helper\n");
    assert_eq!(e, TypeError::ClosureEscape);
}

#[test]
fn string_format_is_a_declared_raising_method() {
    // `String.format` and `StringSpan.format` are the bundled declarations,
    // which raise; a literal's `format` is upstream's non-raising
    // `StringLiteral.format`.
    ok_std(
        "def main():\n    print(\"{} x\".format(1))\n\ndef view() raises -> String:\n    var s: String = StringSpan(\"{}-{}\").format(1, 2)\n    return s\n",
    );
    let error = err_std("def main():\n    var s = String(\"{} x\")\n    print(s.format(1))\n");
    assert!(matches!(error, TypeError::UnhandledRaise(_)), "{error:?}");
}

// --- Statically enforced Mojo rules ---

#[test]
fn rejects_same_scope_redeclaration() {
    let e = err("var x: Int = 1\nvar x: Int = 2\n");
    assert_eq!(e, TypeError::Redeclaration("x".into()));
}

#[test]
fn rejects_reserved_free_and_nested_function_names() {
    for name in ["class", "del", "match", "yield", "case"] {
        let free = format!("def {name}():\n    pass\n");
        assert_eq!(err(&free), TypeError::ReservedName(name.to_string()));

        let nested = format!("def outer():\n    def {name}():\n        pass\n");
        assert_eq!(err(&nested), TypeError::ReservedName(name.to_string()));
    }
}

#[test]
fn rejects_var_redeclaring_param() {
    let e = err("def f(x: Int) -> Int:\n    var x: Int = 1\n    return x\n");
    assert_eq!(e, TypeError::Redeclaration("x".into()));
}

#[test]
fn rejects_return_outside_function() {
    let e = err("return 1\n");
    assert_eq!(e, TypeError::ReturnOutsideFunction);
}

// --- Structs ---

const POINT: &str = "@fieldwise_init\nstruct Point:\n    var x: Int\n    var y: Int\n\n    def sum(self) -> Int:\n        return self.x + self.y\n\n";

#[test]
fn accepts_struct_construction_field_and_method() {
    ok_std(&format!(
        "{POINT}var p: Point = Point(1, 2)\nvar s: Int = p.sum()\nvar a: Int = p.x\n"
    ));
}

#[test]
fn accepts_struct_typed_field_and_chained_access() {
    ok(
        "@fieldwise_init\nstruct Inner:\n    var v: Int\n\n@fieldwise_init\nstruct Outer:\n    var inner: Inner\n    var tag: Int\n\nvar o: Outer = Outer(Inner(5), 9)\nvar v: Int = o.inner.v\n",
    );
}

#[test]
fn rejects_unknown_field() {
    let e = err_std(&format!(
        "{POINT}var p: Point = Point(1, 2)\nvar z: Int = p.z\n"
    ));
    assert!(matches!(e, TypeError::NoSuchField { .. }), "got {e:?}");
}

#[test]
fn rejects_unknown_method() {
    let e = err_std(&format!(
        "{POINT}var p: Point = Point(1, 2)\nvar z: Int = p.nope()\n"
    ));
    assert!(matches!(e, TypeError::NoSuchMethod { .. }), "got {e:?}");
}

#[test]
fn rejects_construction_arity_and_type() {
    assert!(matches!(
        err_std(&format!("{POINT}var p: Point = Point(1)\n")),
        TypeError::ArityMismatch { .. }
    ));
    assert!(matches!(
        err_std(&format!("{POINT}var p: Point = Point(1, True)\n")),
        TypeError::TypeMismatch { .. }
    ));
}

#[test]
fn synthesized_copy_converts_its_argument_to_self() {
    // `Int32(copy=x)` is `SIMD`'s synthesized `copy: Self`, which takes a
    // literal that converts to `Self` and rejects one that does not.
    ok_std("def main():\n    var x: Int32 = 5\n    print(Int32(copy=x), Int32(copy=7))\n");
    let e = err_std("def main():\n    print(Int32(copy=\"s\"))\n");
    assert!(
        matches!(&e, TypeError::TypeMismatch { context, .. } if context.contains("'copy'")),
        "got {e:?}"
    );
}

/// The member names `source`'s checked program reads, its spelled
/// `__getattr_param__` callees among them.
fn checked_member_fields(source: &str) -> Vec<String> {
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    own_expressions(checked)
        .filter_map(|expression| match &expression.op {
            mojito::checked::CheckedOp::Member { field, .. } => Some(field.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn undeclared_member_spells_getattr_param_call() {
    let source = "struct S:\n    var x: Int\n    comptime k = 4\n    def __init__(out self):\n        self.x = 1\n    def __getattr_param__[name: StaticString](self) -> Int:\n        return 5\n\ndef main():\n    var s = S()\n    print(s.x, s.y, S.k)\n";
    let fields = checked_member_fields(source);
    assert_eq!(
        fields
            .iter()
            .filter(|field| *field == "__getattr_param__")
            .count(),
        1,
        "{fields:?}"
    );
    assert!(!fields.iter().any(|field| field == "y"), "{fields:?}");
}

#[test]
fn member_without_getattr_param_hook_is_missing() {
    let e = err_std(
        "struct S:\n    var x: Int\n    def __init__(out self):\n        self.x = 1\n\ndef main():\n    var s = S()\n    print(s.y)\n",
    );
    assert!(matches!(e, TypeError::NoSuchField { .. }), "got {e:?}");
}

#[test]
fn rejects_struct_without_constructor() {
    let e = err("struct P:\n    var x: Int\n\nvar p: P = P(1)\n");
    assert_eq!(e, TypeError::NoConstructor("P".into()));
}

#[test]
fn rejects_unknown_type_annotation() {
    let e = err("var p: Bogus = 1\n");
    assert_eq!(e, TypeError::UnknownType("Bogus".into()));
}

#[test]
fn rejects_member_access_on_non_struct() {
    let e = err_std("var x: Int = 1\nvar y: Int = x.field\n");
    assert!(matches!(e, TypeError::NoSuchField { .. }), "got {e:?}");
}

#[test]
fn checks_method_body_against_field_types() {
    // `get` is declared to return Int but returns a Bool field.
    let e = err(
        "@fieldwise_init\nstruct P:\n    var b: Bool\n\n    def get(self) -> Int:\n        return self.b\n",
    );
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

// --- Numbers: Float64, UInt, conversions ---

#[test]
fn accepts_float64_arithmetic_and_division() {
    ok_std("var x: Float64 = 1.5 + 2.0 * 3.0\nvar y: Float64 = 10.0 / 4.0\nvar ok: Bool = x < y\n");
}

#[test]
fn accepts_uint_via_conversion() {
    ok_std("var u: UInt = UInt(0)\nu = u + UInt(1)\nvar ok: Bool = u < UInt(10)\n");
}

#[test]
fn accepts_numeric_conversions() {
    ok_std(
        "var i: Int = Int(Float64(3.9))\nvar f: Float64 = Float64(3)\nvar u: UInt = UInt(True)\n",
    );
}

#[test]
fn float_literal_to_int_type_checks() {
    // Upstream's `@implicit SIMD.__init__(FloatLiteral)` outranks the
    // `Intable` overload; its float-dtype assert fails at elaboration
    // (`compiler_test`'s `float_literal_into_an_integer_lane_fails_its_assert`).
    ok_std("def main():\n    var i = Int(3.9)\n    var u = UInt(3.0)\n");
}

#[test]
fn int_literal_coerces_to_uint_and_float() {
    // Literal coercion: bare literals materialize to the annotated type.
    ok_std("var u: UInt = 0\nvar f: Float64 = 3\nvar g: Float64 = 1 + 2\nu = u + 1\n");
}

#[test]
fn literal_arithmetic_mixes_but_concrete_types_do_not() {
    // Mixing two literals is fine (`1.0 + 2` is Float64)...
    ok_std("var x: Float64 = 1.0 + 2\n");
    // ...but mixing two *concrete* numeric types is rejected.
    let e = err_std("var i: Int = 1\nvar u: UInt = UInt(2)\nvar bad: Int = i + u\n");
    assert!(matches!(e, TypeError::BadOperator { .. }), "got {e:?}");
}

#[test]
fn true_division_keeps_integers_and_divides_a_literal_pair_exactly() {
    // `/` over `Int`s is `SIMD.__truediv__` and stays an `Int`; only a
    // literal pair divides exactly, so `7 / 2` is the `FloatLiteral` 3.5.
    ok_std("var x: Float64 = 7 / 2\n");
    ok_std("def main():\n    var a: Int = 7\n    var x: Int = a / 2\n    a /= 2\n");
    let e = err_std("def main():\n    var a: Int = 7\n    var x: Float64 = a / 2\n");
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn floor_div_mod_pow_preserve_type() {
    ok_std(
        "var a: Int = 7 // 2\nvar b: Int = 7 % 2\nvar c: Int = 2 ** 10\nvar d: Float64 = 7.0 // 2.0\n",
    );
}

#[test]
fn accepts_unary_minus_on_uint() {
    // `SIMD.__neg__` asserts only a numeric dtype, so an unsigned operand
    // negates as at the pin.
    ok_std("def main():\n    var u: UInt = UInt(1)\n    var n: UInt = -u\n");
}

#[test]
fn rejects_cross_numeric_equality() {
    let e = err_std("var ok: Bool = Int(1) == UInt(1)\n");
    assert!(matches!(e, TypeError::BadOperator { .. }), "got {e:?}");
}

#[test]
fn conversion_of_string_raises() {
    // A string converts through the `IntableRaising` initializer, which a
    // non-raising context must handle.
    ok_std("def main() raises:\n    var i = Int(\"5\")\n");
    let e = err_std("def main():\n    var i = Int(\"5\")\n");
    assert!(matches!(e, TypeError::UnhandledRaise(_)), "got {e:?}");
}

// --- Assignment ---

#[test]
fn accepts_assignment_keeping_the_declared_type() {
    ok_std("var x: Int = 1\nx = 2\nx = x + 40\n");
}

#[test]
fn accepts_assignment_to_an_outer_variable_from_a_loop() {
    ok_std("var total: Int = 0\nfor i in range(10):\n    total = total + i\n");
}

#[test]
fn var_less_introduction_is_rejected() {
    // Mojito requires `var` to declare a new variable; a bare assignment to an
    // undeclared name is a hard error (matching Mojo's single declaration path).
    assert!(matches!(
        err("x = 1\n"),
        TypeError::AssignToUndeclared(name) if name == "x"
    ));
}

#[test]
fn walrus_introduction_is_rejected() {
    // A walrus only updates a name already in scope, as the pinned Mojo does
    // since 1.2.0.dev2026092105 ("use of unknown declaration 'n'").
    assert!(matches!(
        err("var one: Int = (n := 1)\n"),
        TypeError::AssignToUndeclared(name) if name == "n"
    ));
    ok("var n: Int = 0\nvar one: Int = (n := 1)\nprint(n)\n");
}

#[test]
fn var_is_block_scoped_and_bare_assignment_needs_prior_declaration() {
    // Reassigning a declared `var` from inside a branch is fine.
    ok("def f() -> Int:\n    var value = 0\n    if True:\n        value = 7\n    return value\n");

    // A `var` declared inside a block does not leak past it — reading it after the
    // block is an undefined-variable error, not a function-scoped binding.
    assert!(matches!(
        err("def f() -> Int:\n    if True:\n        var value = 7\n    return value\n"),
        TypeError::UndefinedVariable(name) if name == "value"
    ));

    // A bare assignment nested in a block still requires `var` to declare.
    assert!(matches!(
        err("def f() -> Int:\n    if True:\n        value = 7\n    return value\n"),
        TypeError::AssignToUndeclared(name) if name == "value"
    ));
}

#[test]
fn rejects_assignment_of_wrong_type() {
    let e = err("var x: Int = 1\nx = True\n");
    match e {
        TypeError::TypeMismatch {
            expected, found, ..
        } => {
            assert_eq!(expected, "Int");
            assert_eq!(found, "Bool");
        }
        other => panic!("expected a type mismatch, got {other:?}"),
    }
}

#[test]
fn rejects_assigning_a_closure() {
    // A capture-free nested `def` is a thin function value and binds like any
    // other value; a capturing closure is its own storage struct, which the
    // thin binding does not hold.
    let e = err(
        "def outer():\n    var n = 1\n    def f() -> Int:\n        return 1\n    var h = f\n    def g() {n} -> Int:\n        return n\n    h = g\n",
    );
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

// --- Control flow: if / while / for / break / continue ---

#[test]
fn accepts_if_elif_else() {
    ok_std(
        "var x: Int = 3\nif x > 0:\n    var a: Int = 1\nelif x == 0:\n    var b: Int = 2\nelse:\n    var c: Int = 3\n",
    );
}

#[test]
fn accepts_while_with_bool_condition() {
    ok("if True:\n    while False:\n        break\n");
}

#[test]
fn accepts_for_over_range_with_int_loop_var() {
    // The loop variable is Int and is in scope in the body.
    ok_std("for i in range(10):\n    var x: Int = i + 1\n");
}

#[test]
fn accepts_range_with_one_two_or_three_args() {
    ok("for i in range(0, 10, 2):\n    pass\n");
}

#[test]
fn accepts_break_and_continue_inside_loop() {
    ok_std("for i in range(10):\n    if i == 5:\n        break\n    continue\n");
}

#[test]
fn checks_owned_iteration_and_collection_comprehensions() {
    let move_only = "struct Item:\n    var value: Int\n    def __init__(out self, value: Int):\n        self.value = value\n\n";
    ok_std(&format!(
        "{move_only}def main():\n    var values: List[Item] = [Item(1), Item(2)]\n    for var item in values^:\n        print(item.value)\n"
    ));
    // Binding convention and source mode are independent: a `var` target over a
    // borrowed source binds a mutable copy, and an immutable target over a
    // consumed source is accepted. Neither the old `var`-requires-transfer nor
    // transfer-requires-`var` coupling exists any longer.
    ok_std(
        "def main():\n    var values: List[Int] = [1, 2]\n    for var item in values:\n        item += 1\n        print(item)\n",
    );
    ok_std(
        "def main():\n    var values: List[Int] = [1, 2]\n    for item in values^:\n        print(item)\n",
    );
    // An unadorned target is immutable regardless of the source mode, so
    // mutating it is rejected.
    assert!(matches!(
        err_std("def main():\n    var values: List[Int] = [1, 2]\n    for item in values:\n        item += 1\n"),
        TypeError::ImmutableInPlaceDestination(name) if name == "item"
    ));

    ok_std(
        "def main() raises:\n    var xs = [x * x for x in range(5) if x % 2 == 0]\n    var s = {x % 3 for x in range(8)}\n    var d = {x: x * x for x in range(4)}\n    print(len(xs), len(s), d[3])\n",
    );

    // Current Mojo bounds owned iteration at `Movable & Deinitable` elements:
    // a linear List rejects even when the loop would exhaust the source.
    let linear = "@explicit_destroy(\"close Item\")\nstruct Linear(Deinitable where False):\n    var value: Int\n    def __init__(out self, value: Int):\n        self.value = value\n    def close(deinit self):\n        pass\n\n";
    assert!(matches!(
        err_std(&format!(
            "{linear}def main():\n    var values: List[Linear] = [Linear(1), Linear(2)]\n    for var item in values^:\n        item^.close()\n"
        )),
        TypeError::Unsupported(message) if message.contains("requires 'Movable & Deinitable' elements")
    ));
}

#[test]
fn comprehension_binders_are_lexical_and_enforce_linear_cleanup() {
    ok_std(
        "def main():\n    var x = 100\n    var values = [x for x in range(3)]\n    print(x, values)\n",
    );
    ok_std(
        "def main():\n    var values = [x for x in range(2) for x in range(x + 1)]\n    print(values)\n",
    );
    // A clause's target ends no statement: the declaration around it is still
    // being checked.
    ok_std(
        "def main() raises:\n    var pairs = [(1, 2), (3, 4)]\n    var [a, b] = [x + y for (x, y) in pairs]\n    print(a, b)\n",
    );

    // A linear-element List comprehension rejects at iterator selection: owned
    // iteration requires `Movable & Deinitable` elements (current Mojo bounds).
    let linear = "@explicit_destroy(\"close Item\")\nstruct Item(Deinitable where False):\n    var value: Int\n    def __init__(out self, value: Int):\n        self.value = value\n    def close(deinit self):\n        pass\n\n";
    assert!(matches!(
        err_std(&format!(
            "{linear}def main():\n    var values: List[Item] = [Item(1)]\n    var result = [item^.close() for var item in values^]\n"
        )),
        TypeError::Unsupported(message) if message.contains("requires 'Movable & Deinitable' elements")
    ));
}

#[test]
fn collection_displays_use_parameter_and_return_context() {
    ok_std(
        "from std.collections.set import Set\n\ndef consume(values: Set[Float64]):\n    pass\n\ndef empty() -> Set[Float64]:\n    return {}\n\ndef numbers() -> Set[Float64]:\n    return {1, 2}\n\ndef main():\n    consume({})\n    consume({1, 2})\n    print(empty(), numbers())\n",
    );
    ok_std(
        "def consume(values: Dict[String, Float64]):\n    pass\n\ndef main():\n    consume({})\n    consume({\"one\": 1, \"two\": 2})\n",
    );
}

#[test]
fn dict_display_requires_literal_constructor_availability() {
    let movable = "struct M(Movable):\n    var v: Int\n\n    def __init__(out self, v: Int):\n        self.v = v\n\n";
    // An empty display is `Dict()`, which asks nothing of the value.
    ok_std(&format!(
        "{movable}def main():\n    var d: Dict[Int, M] = {{}}\n    print(len(d))\n"
    ));
    ok_std(
        "def main():\n    var d = {1: String(\"a\")}\n    var e: Dict[Int, Int] = {2: 3}\n    print(len(d), len(e))\n",
    );
    for source in [
        format!("{movable}def main():\n    var d = {{1: M(1)}}\n    print(len(d))\n"),
        format!("{movable}def main():\n    var d: Dict[Int, M] = {{1: M(1)}}\n    print(len(d))\n"),
    ] {
        assert!(matches!(
            err_std(&source),
            TypeError::BadCall { func, reason } if func == "Dict" && reason.contains("violated constraint")
        ));
    }
}

#[test]
fn rejects_non_bool_if_condition() {
    let e = err("if (1, 2):\n    pass\n");
    match e {
        TypeError::TypeMismatch {
            expected, found, ..
        } => {
            assert_eq!(expected, "Bool");
            assert_eq!(found, "Tuple[Int, Int]");
        }
        other => panic!("expected a type mismatch, got {other:?}"),
    }
}

#[test]
fn rejects_non_bool_while_condition() {
    let e = err("while (1, 2):\n    pass\n");
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn rejects_for_over_non_range() {
    let e = err_std("for i in 5:\n    pass\n");
    assert!(
        matches!(&e, TypeError::NoSuchMethod { object_type, method }
            if object_type == "IntLiteral[5]" && method == "__iter__"),
        "got {e:?}"
    );
}

#[test]
fn rejects_range_with_non_int_argument() {
    let e = err("for i in range(True):\n    pass\n");
    assert!(
        matches!(&e, TypeError::BadCall { func, .. } if func == "range"),
        "got {e:?}"
    );
}

#[test]
fn rejects_range_with_no_arguments() {
    let e = err("for i in range():\n    pass\n");
    assert!(
        matches!(&e, TypeError::BadCall { func, .. } if func == "range"),
        "got {e:?}"
    );
}

#[test]
fn rejects_break_outside_loop() {
    let e = err("break\n");
    assert_eq!(e, TypeError::BreakOutsideLoop);
}

#[test]
fn rejects_continue_outside_loop() {
    let e = err("continue\n");
    assert_eq!(e, TypeError::ContinueOutsideLoop);
}

#[test]
fn rejects_break_in_nested_def_inside_loop() {
    // A function boundary resets the loop context.
    let e = err("while True:\n    def g() -> Int:\n        break\n        return 1\n");
    assert_eq!(e, TypeError::BreakOutsideLoop);
}

#[test]
fn loop_variable_does_not_leak_after_for() {
    // `i` is scoped to the loop body, so it is undefined afterwards.
    let e = err("for i in range(3):\n    pass\nvar x: Int = i\n");
    assert_eq!(e, TypeError::UndefinedVariable("i".into()));
}

// --- Parameterization (generics) ---

/// A generic `Pair[T]` struct used by several tests below.
const PAIR: &str = "@fieldwise_init\nstruct Pair[T: Copyable & Movable & Deinitable]:\n    var left: Self.T\n    var right: Self.T\n";

#[test]
fn accepts_generic_struct_construction_and_member() {
    ok(&format!(
        "{PAIR}var p: Pair[Int] = Pair(3, 4)\nvar a: Int = p.left\nvar b: Int = p.right\n"
    ));
}

#[test]
fn infers_struct_type_argument_from_construction() {
    // No explicit `Pair[Int]` annotation: T is inferred from the arguments.
    ok(&format!(
        "{PAIR}var p: Pair[Float64] = Pair(1.5, 2.5)\nvar f: Float64 = p.left\n"
    ));
}

#[test]
fn accepts_generic_function_identity() {
    ok_std(
        "def id[T: ImplicitlyCopyable & Movable](x: T) -> T:\n    return x\n\nvar n: Int = id(5)\nvar s: String = id(\"hi\")\n",
    );
}

#[test]
fn accepts_generic_function_over_generic_struct() {
    ok(&format!(
        "{PAIR}def first[T: ImplicitlyCopyable & Movable & Deinitable](p: Pair[T]) -> T:\n    return p.left\n\nvar p: Pair[Int] = Pair(1, 2)\nvar x: Int = first(p)\n"
    ));
}

#[test]
fn accepts_generic_struct_method_returning_self_param() {
    ok(
        "@fieldwise_init\nstruct Box[T: ImplicitlyCopyable & Movable & Deinitable]:\n    var val: Self.T\n\n    def get(self) -> Self.T:\n        return self.val\n\nvar b: Box[Int] = Box(7)\nvar g: Int = b.get()\n",
    );
}

#[test]
fn rejects_operator_on_opaque_type_parameter() {
    // An unconstrained `T` supports no operators.
    let e = err("def bad[T: Copyable & Movable](x: T) -> T:\n    return x + x\n");
    assert!(matches!(e, TypeError::BadOperator { .. }), "got {e:?}");
}

#[test]
fn rejects_wrong_struct_type_argument() {
    let e = err(&format!("{PAIR}var p: Pair[Int] = Pair(1.5, 2.5)\n"));
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn rejects_conflicting_type_parameter_solutions() {
    // A literal argument coerces to the parameter an earlier argument bound
    // (`Pair(1.0, 2)` is `Pair[Float64]`, as upstream widens); an argument
    // that cannot coerce is a conflict, not a fresh solution.
    ok(&format!("{PAIR}var p: Pair[Float64] = Pair(1.0, 2)\n"));
    let e = err(&format!("{PAIR}var p = Pair(1.0, \"x\")\n"));
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn display_arguments_convert_at_an_explicitly_bound_parameter() {
    // The bracket binds `C` before any argument is typed, as upstream binds
    // a call's explicit parameters first: displays of different lengths
    // both convert to the bound `List[Int]`, rather than solving `C` from
    // each display and comparing the two. An argument that cannot convert
    // to the binding is still a mismatch.
    let two = "@fieldwise_init\nstruct Two[C: Copyable & Deinitable]:\n    var a: Self.C\n    var b: Self.C\n\n";
    ok_std(&format!(
        "{two}def f[T: Copyable](a: T, b: T):\n    pass\n\ndef main():\n    var t = Two[List[Int]]([3, 4], [5])\n    f[List[Int]]([1], [2, 3])\n"
    ));
    let e = err_std(&format!(
        "{two}def main():\n    var t = Two[List[Int]]([3, 4], \"x\")\n"
    ));
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn rejects_unknown_trait_bound() {
    let e = err("def bad[T: Frobnicate](x: T) -> T:\n    return x\n");
    assert_eq!(e, TypeError::UnknownTrait("Frobnicate".into()));
}

#[test]
fn rejects_bare_type_parameter_as_struct_field() {
    // Inside a struct a parameter must be written `Self.T`, not bare `T`.
    let e = err("@fieldwise_init\nstruct Bad[T: Copyable & Movable]:\n    var v: T\n");
    assert_eq!(e, TypeError::UnqualifiedStructParam("T".into()));
}

#[test]
fn rejects_wrong_type_argument_count() {
    let e = err(
        "@fieldwise_init\nstruct Box[T: Copyable & Movable & Deinitable]:\n    var v: Self.T\n\nvar b: Box[Int, Int] = Box(1)\n",
    );
    assert!(
        matches!(
            e,
            TypeError::WrongTypeArgCount {
                expected: 1,
                got: 2,
                ..
            }
        ),
        "got {e:?}"
    );
}

#[test]
fn applies_a_simd_generator_member() {
    ok_std("def main():\n    var w: SIMD[DType.int32, 4]._T[2] = SIMD[DType.int32, 2](5, 6)\n");
}

#[test]
fn binds_a_member_application_through_its_parameter_list() {
    let members = "struct S[T: AnyType]:\n    comptime Of[U: AnyType] = Int\n\n\
                   struct P:\n    comptime Buf[n: Int] = SIMD[DType.int64, n]\n    \
                   comptime Two[a: Int, b: Int] = a + b\n\n";
    ok_std(&format!(
        "{members}def main():\n    var a: S[Int].Of[Bool] = 1\n    \
         var b: P.Buf[2] = SIMD[DType.int64, 2](1)\n    var c: Int = P.Two[1, b=2]\n"
    ));
    let e = err_std(&format!(
        "{members}def main():\n    var a: S[Int].Of[Bool, Int] = 1\n"
    ));
    assert!(
        matches!(
            e,
            TypeError::WrongTypeArgCount {
                expected: 1,
                got: 2,
                ..
            }
        ),
        "got {e:?}"
    );
    let e = err_std(&format!(
        "{members}def main():\n    var b: P.Buf[Bool] = 1\n"
    ));
    assert!(
        matches!(&e, TypeError::ParamValueType { param, .. } if param == "n"),
        "got {e:?}"
    );
    let e = err_std(&format!(
        "{members}def main():\n    var c: Int = P.Two[1, c=2]\n"
    ));
    assert!(matches!(e, TypeError::Unsupported(_)), "got {e:?}");
}

#[test]
fn closes_a_parameterized_type_member_over_the_struct_pack() {
    let member = "struct W[*Ts: AnyType]:\n    comptime E[id: Int]: AnyType = Self.Ts[id]\n\n";
    ok_std(&format!(
        "{member}def main():\n    var x: W[Bool, Int].E[1] = 6\n    \
         var b: W[Bool, Int].E[0] = True\n"
    ));
    let e = err_std(&format!(
        "{member}def main():\n    var x: W[Bool, Int].E[0] = 6\n"
    ));
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn a_parameterized_mlir_attr_member_whose_body_is_a_type_is_a_type_template() {
    let program = checked_with_std(
        "from std.builtin.variadics import _MLIR\n\n\
         struct RawList[Trait: type_of(AnyType), //, values: _MLIR.KGENParamListType[Trait]]:\n    \
         comptime _mlir_type = _MLIR.KGENParamListType[Self.Trait]\n    \
         comptime get[idx: SIMDLength] = __mlir_attr[\n        \
         `#kgen.param_list.get<:`, Self._mlir_type, ` `, +Self.values, `, `,\n        \
         idx._mlir_value, `> : `, +Self.Trait,\n    ]\n    \
         comptime next[i: Int]: Int = i + 1\n\n\
         def main():\n    \
         var x: RawList[TypeList.of[Trait=AnyType, Int, Bool].values].get[1] = True\n    \
         print(x)\n",
    )
    .expect("checks");
    let checked = program.checked();
    let facts = checked.conformances();
    // The type body is a type template; read unapplied it is also the
    // generator the elaborator answers a symbolic `g[1]` from.
    let types: Vec<&str> = facts.parameterized_associated["RawList"]
        .iter()
        .map(|member| member.name.as_str())
        .collect();
    assert_eq!(types, ["get"]);
    let values: Vec<&str> = facts.parameterized_values["RawList"]
        .iter()
        .map(|member| member.name.as_str())
        .collect();
    assert_eq!(values, ["get", "next"]);
    // A body the builder rejects reports its own failure, not its head:
    // the pin, too, rejects an `Int` where the attribute takes an `index`.
    let e = err_std(
        "from std.builtin.variadics import _MLIR\n\n\
         struct L[Trait: type_of(AnyType), //, values: _MLIR.KGENParamListType[Trait]]:\n    \
         comptime _mlir_type = _MLIR.KGENParamListType[Self.Trait]\n    \
         comptime get[idx: Int] = __mlir_attr[\n        \
         `#kgen.param_list.get<:`, Self._mlir_type, ` `, +Self.values, `, `,\n        \
         idx, `> : `, +Self.Trait,\n    ]\n\n\
         def main():\n    pass\n",
    );
    assert!(
        e.to_string()
            .contains("the index of '#kgen.param_list.get'"),
        "got {e:?}"
    );
}

#[test]
fn a_parameterized_member_declared_the_type_of_all_types_keeps_a_type_body() {
    let program = checked_with_std(
        "comptime Raw[i: Int]: __mlir_type.`!kgen.type` = Int\n\n\
         struct S:\n    \
         comptime Lanes[n: Int]: __mlir_type.`!kgen.type` = SIMD[DType.int64, n]\n\n\
         def main():\n    \
         var x: Raw[0] = 1\n    \
         var y: S.Lanes[2] = SIMD[DType.int64, 2](3, 4)\n    \
         print(x, y)\n",
    )
    .expect("checks");
    let checked = program.checked();
    let types: Vec<&str> = checked.conformances().parameterized_associated["S"]
        .iter()
        .map(|member| member.name.as_str())
        .collect();
    assert_eq!(types, ["Lanes"]);
    // No value converts to the type of all types, as at the pin.
    for source in [
        "comptime Raw[i: Int]: __mlir_type.`!kgen.type` = i\n\n\
         def main():\n    print(Raw[0])\n",
        "struct S:\n    comptime Raw[i: Int]: __mlir_type.`!kgen.type` = 3\n\n\
         def main():\n    pass\n",
    ] {
        let e = err_std(source);
        assert!(
            matches!(&e, TypeError::MetatypeConversion { expected, .. } if expected == "__TypeOfAllTypes"),
            "got {e:?}"
        );
    }
}

#[test]
fn a_type_of_all_types_requirement_admits_a_type_witness() {
    // `!kgen.type` admits every type, so a trait requirement it declares
    // is a type requirement, plain or parameterized, as at the pin.
    let checked = checked_with_std(
        "trait HasRaw:\n    comptime Raw: __mlir_type.`!kgen.type`\n    \
         comptime Lanes[n: Int]: __mlir_type.`!kgen.type`\n\n\
         struct S(HasRaw):\n    comptime Raw: __mlir_type.`!kgen.type` = Int\n    \
         comptime Lanes[n: Int]: __mlir_type.`!kgen.type` = SIMD[DType.int64, n]\n\n\
         def main():\n    var x: S.Raw = 5\n    var y: S.Lanes[2] = SIMD[DType.int64, 2](3, 4)\n    \
         print(x, y)\n",
    );
    assert!(checked.is_ok(), "got {:?}", checked.err());
    // A value witnesses no type requirement, and no value body converts to
    // a metatype.
    let e = err_std(
        "trait HasRaw:\n    comptime Raw: __mlir_type.`!kgen.type`\n\n\
         struct S(HasRaw):\n    comptime Raw = 3\n\n\
         def main():\n    pass\n",
    );
    assert!(
        matches!(e, TypeError::TraitComptimeMemberMismatch { .. }),
        "got {e:?}"
    );
    for (source, expected) in [
        (
            "struct S:\n    comptime X: __mlir_type.`!kgen.type` = 3\n\n\
             def main():\n    pass\n",
            "__TypeOfAllTypes",
        ),
        (
            "struct S:\n    comptime X: Movable = 3\n\n\
             def main():\n    pass\n",
            "Movable",
        ),
        (
            "comptime R[i: Int]: Movable = i\n\n\
             def main():\n    pass\n",
            "Movable",
        ),
    ] {
        let e = err_std(source);
        assert!(
            matches!(&e, TypeError::MetatypeConversion { expected: got, .. } if got == expected),
            "got {e:?}"
        );
    }
}

#[test]
fn closes_an_earlier_member_as_a_bracket_value() {
    let boxed = "struct Box[n: Int]:\n    def __init__(out self):\n        pass\n\n\
                 struct S:\n    comptime n = 3\n    comptime B = Box[Self.n]\n\n";
    ok(&format!("{boxed}def main():\n    var b: S.B = Box[3]()\n"));
    let e = err(&format!("{boxed}def main():\n    var b: S.B = Box[4]()\n"));
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
    // A trait's requirement over its own value member matches the witness.
    ok(&format!(
        "{boxed}trait HasK:\n    comptime K: Int\n\n    def get(self) -> Box[Self.K]:\n        ...\n\n\
         struct A(HasK):\n    comptime K = 3\n\n    def get(self) -> Box[Self.K]:\n        return Box[3]()\n"
    ));
}

#[test]
fn rejects_type_arguments_on_non_generic_struct() {
    let e = err("@fieldwise_init\nstruct Point:\n    var x: Int\n\nvar p: Point[Int] = Point(1)\n");
    assert!(
        matches!(
            e,
            TypeError::WrongTypeArgCount {
                expected: 0,
                got: 1,
                ..
            }
        ),
        "got {e:?}"
    );
}

#[test]
fn generic_call_sites_record_their_resolved_instantiations() {
    // Every bound-generic call node carries its resolved compile-time
    // arguments as its attribute for the elaborator — explicit and inferred
    // alike. A string literal argument materializes as `String`, so the
    // program links the prelude.
    let program = checked_with_std(
        "def pick[T: Movable](var x: T) -> T:\n    return x^\n\ndef main():\n    var a = pick[Int](1)\n    var b = pick(\"s\")\n",
    )
    .expect("check");
    let (ctx, checked) = (program.context(), program.checked());
    let mut picks: Vec<String> = checked
        .expressions()
        .iter()
        .filter(|node| matches!(&node.op, mojito::checked::CheckedOp::Call { name, .. } if name == "pick"))
        .filter_map(|node| {
            let arguments = node.op.callee()?.instantiated_args.as_ref()?;
            let [PayloadTyArg::Ty(argument)] = arguments.as_slice() else {
                panic!("one type argument, got {arguments:?}");
            };
            Some(spelled(ctx, AstType(*argument)))
        })
        .collect();
    picks.sort();
    assert_eq!(picks, ["Int", "String"]);
}

#[test]
fn closed_bracket_arguments_are_the_calls_parameter_attributes() {
    // A bracket argument solved to a closed value is compile-time data on the
    // call, as Mojo's parameter attribute is: the checked call carries it as
    // an attribute, so the emitter lowers no code for it. An argument over the
    // caller's binder is open and stays a value node. A struct construction,
    // or a tuple holding one, is no closed value: it is the application of its
    // `__init__` the elaborator evaluates.
    let source = "@fieldwise_init\nstruct Q(ImplicitlyCopyable):\n    var a: Int\n\ndef tup[p: Tuple[Int, Q]]():\n    print(p[0])\n\ndef one[q: Q]():\n    print(q.a)\n\ndef s[n: Int]():\n    print(n)\n\ndef f[n: Int]():\n    s[n]()\n\ndef main():\n    tup[(1, Q(8))]()\n    one[Q(8)]()\n    s[1 + 2]()\n    f[2]()\n";
    let program = checked_with_std(source).expect("check");
    let (ctx, checked) = (program.context(), program.checked());
    let is_value = |arguments: &[mojito::checked::CheckedParamArg]| {
        matches!(arguments, [mojito::checked::CheckedParamArg::Value(_)])
    };
    let is_application = |arguments: &[mojito::checked::CheckedParamArg]| {
        matches!(
            arguments,
            [mojito::checked::CheckedParamArg::Attribute {
                value: Some(argument),
                ..
            }] if is_symbolic(ctx, argument)
        )
    };
    let tup = bracket_arguments(checked, "tup");
    assert!(
        tup.iter()
            .all(|arguments| is_value(arguments) || is_application(arguments)),
        "{tup:#?}"
    );
    let one = bracket_arguments(checked, "one");
    assert!(
        one.iter()
            .all(|arguments| is_value(arguments) || is_application(arguments)),
        "{one:#?}"
    );
    let scalar = bracket_arguments(checked, "s");
    assert!(
        scalar.iter().any(|arguments| matches!(
            arguments.as_slice(),
            [mojito::checked::CheckedParamArg::Attribute {
                value: Some(argument),
                ..
            }] if argument.as_constant(ctx) == Some(ParamKey::int(ctx, 3))
        )),
        "{scalar:#?}"
    );
    assert!(
        scalar.iter().any(|arguments| is_value(arguments)),
        "{scalar:#?}"
    );
}

#[test]
fn forwarded_callable_binder_is_the_calls_parameter_attribute() {
    // `g[f]()` inside `fwd[f: def() thin -> Int]` forwards the enclosing
    // binder as Mojo's call does, as the attribute `#kgen.param.decl.ref`
    // alone: the checked call carries it as an attribute, not a value node.
    let source = "def seven() -> Int:\n    return 7\n\ndef g[f: def() thin -> Int]() -> Int:\n    return f()\n\ndef fwd[f: def() thin -> Int]() -> Int:\n    return g[f]()\n\ndef main():\n    print(fwd[seven]())\n";
    let program = checked_with_std(source).expect("check");
    let (ctx, checked) = (program.context(), program.checked());
    let forwarded = bracket_arguments(checked, "g");
    assert!(
        matches!(
            forwarded.as_slice(),
            [arguments] if matches!(
                arguments.as_slice(),
                [mojito::checked::CheckedParamArg::Attribute {
                    value: Some(argument),
                    ..
                }] if is_symbolic(ctx, argument)
            )
        ),
        "{forwarded:#?}"
    );
}

#[test]
fn abstract_element_copyability_derives_from_member_bounds() {
    // A `C.Element` copy is proven by the bound trait's member declaration,
    // never vacuously: a Movable-only element cannot be returned by copy from
    // a generic loop, while a Copyable-only element still needs an explicit
    // copy and an ImplicitlyCopyable element may be returned directly.
    let movable = "trait Items:\n    comptime Element: Movable\n\ndef first[C: Items](xs: C) raises -> C.Element:\n    for item in xs:\n        return item\n    raise \"empty\"\n";
    // A Movable-only element is not `Deinitable` either, which the loop
    // item's abandonment judges first.
    let error = err_std(movable);
    assert!(
        matches!(&error, TypeError::TraitNotSatisfied { ty, trait_name, .. }
            if ty == "C.Element" && trait_name == "Deinitable"),
        "got {error:?}"
    );
    let copyable = "trait Items:\n    comptime Element: Copyable & Movable\n\ndef first[C: Items](xs: C) raises -> C.Element:\n    for item in xs:\n        return item\n    raise \"empty\"\n";
    assert!(matches!(err_std(copyable), TypeError::ImplicitCopy { .. }));
    let implicit = "trait Items:\n    comptime Element: ImplicitlyCopyable & Movable\n\ndef first[C: Items](xs: C) raises -> C.Element:\n    for item in xs:\n        return item\n    raise \"empty\"\n";
    ok_std(implicit);
}

#[test]
fn abstract_bound_for_ref_is_rejected() {
    // A generic bound advances through its iterator's `__next__`
    // requirement, which yields `Element` values — mutating the
    // per-iteration copy would silently lose writes, so a `ref` target is
    // rejected in both statement and comprehension form.
    let header = "@fieldwise_init\nstruct StopIteration:\n    pass\n\ntrait ItemIterator:\n    comptime Element: Movable\n    def __next__(mut self) raises StopIteration -> Self.Element: ...\n\ntrait Items:\n    comptime Element: Movable\n    comptime Iter: ItemIterator\n    def __iter__(ref self) -> Self.Iter: ...\n\n";
    let statement =
        format!("{header}def touch[C: Items](xs: C):\n    for ref x in xs:\n        pass\n");
    let error = err_std(&statement);
    assert!(
        matches!(&error, TypeError::Unsupported(message) if message.contains("generic Iterable bound")),
        "got {error:?}"
    );
    let comprehension =
        format!("{header}def collect[C: Items](xs: C):\n    var ys = [x for ref x in xs]\n");
    let error = err_std(&comprehension);
    assert!(
        matches!(&error, TypeError::Unsupported(message) if message.contains("generic Iterable bound")),
        "got {error:?}"
    );
}

#[test]
fn a_declarations_own_parameters_shadow_module_bindings() {
    // A parametric function type's own binder over a module function of its
    // name.
    ok_std(
        "def width[dt: DType]() -> Int:\n    return 1\n\nstruct H[dtype: DType]:\n    comptime _T = SIMD[Self.dtype, _]\n\n    @staticmethod\n    def apply[func: def[width: Int](Self._T[width]) thin -> Self._T[width]](x: Self._T[4]) -> Self._T[4]:\n        return func[4](x)\n\ndef twice[w: Int](x: SIMD[DType.int32, w]) -> SIMD[DType.int32, w]:\n    return x * 2\n\ndef main():\n    print(H[DType.int32].apply[twice](SIMD[DType.int32, 4](1)))\n",
    );
    // A type parameter over a module constant of its name, in a type
    // argument and a local type alias's construction.
    ok_std(
        "comptime T = (2, 3)\n\ndef g[T: Writable & ImplicitlyCopyable & Deinitable](x: List[T]) -> Int:\n    return len(x)\n\ndef h[T: Intable]() -> Int:\n    comptime I = SIMD[DType.int64, 1]\n    return Int(I(0))\n\ndef main():\n    print(g([1, 2]), T[1], h[Int]())\n",
    );
    // A callable parameter over a module function of its name.
    ok_std(
        "@unavailable(\"use g instead\")\ndef f(x: Int) -> Int:\n    ...\n\ndef apply[f: def(Int) thin -> Int](x: Int) -> Int:\n    return f(x)\n\ndef g(x: Int) -> Int:\n    return x + 1\n\ndef main():\n    print(apply[g](1))\n",
    );
    // A runtime parameter over a module function of its name, in its
    // signature's `origin_of`: a user `make` and the library's `reversed`.
    ok_std(
        "struct View[o: Origin](Copyable, Movable):\n    var n: Int\n\n    def __init__(out self, n: Int):\n        self.n = n\n\nstruct Box(Copyable, Movable):\n    var x: Int\n\n    def __init__(out self, x: Int):\n        self.x = x\n\n    def view(ref self) -> View[origin_of(self)]:\n        return View[origin_of(self)](self.x)\n\ndef make(ref value: Box) -> View[origin_of(value)]:\n    return value.view()\n\ndef value() -> Int:\n    return 3\n\ndef main():\n    var b = Box(4)\n    print(make(b).n, value())\n    for x in reversed([1, 2]):\n        print(x)\n",
    );
    // The parameter still names its own place: a view of another argument
    // does not convert to it.
    let error = err_std(
        "struct View[o: Origin](Copyable, Movable):\n    var n: Int\n\n    def __init__(out self, n: Int):\n        self.n = n\n\nstruct Box(Copyable, Movable):\n    var x: Int\n\n    def __init__(out self, x: Int):\n        self.x = x\n\ndef mk(ref b: Box) -> View[origin_of(b)]:\n    return View[origin_of(b)](b.x)\n\ndef make(ref value: Box, ref other: Box) -> View[origin_of(value)]:\n    return mk(other)\n\ndef value() -> Int:\n    return 3\n\ndef main():\n    var b = Box(4)\n    var c = Box(5)\n    print(make(b, c).n, value())\n",
    );
    assert!(
        matches!(&error, TypeError::OriginIdentityMismatch { .. }),
        "got {error:?}"
    );
}

#[test]
fn an_abstract_call_through_a_ref_clause_binds_its_binder() {
    // `origin_of(self)` in an associated-type result binds upstream's
    // `origin_of(o)` through a declared `ref[o]` argument, as the
    // signature reads `origin_of(xs)`.
    ok_std(
        "def first[m: Bool, //, o: Origin[mut=m], T: Iterable](ref[o] xs: T) -> T.IteratorType[origin_of(xs)]:\n    return xs.__iter__()\n\ndef main() raises:\n    var xs: List[Int] = [1, 2, 3]\n    var it = first(xs)\n    print(it.__next__())\n",
    );
    // Another argument's binder is a different origin.
    let error = err_std(
        "def first[m: Bool, //, o: Origin[mut=m], p: Origin[mut=m], T: Iterable](ref[o] xs: T, ref[p] ys: T) -> T.IteratorType[origin_of(ys)]:\n    return xs.__iter__()\n",
    );
    assert!(
        matches!(&error, TypeError::TypeMismatch { .. }),
        "got {error:?}"
    );
    // `origin_of(o)` is not `o` in an abstract application, in a return
    // and in a body annotation, which reads `origin_of(xs)` as `o`.
    for source in [
        "def first[m: Bool, //, o: Origin[mut=m], T: Iterable](ref[o] xs: T) -> T.IteratorType[o]:\n    return xs.__iter__()\n",
        "def first[o: Origin, T: Iterable](ref[o] xs: T):\n    var it: T.IteratorType[origin_of(xs)] = xs.__iter__()\n    _ = it^\n",
    ] {
        let error = err_std(source);
        assert!(
            matches!(&error, TypeError::TypeMismatch { found, .. } if found.contains("origin_of(")),
            "got {error:?}"
        );
    }
    // A bare `ref` argument's implicit binder is already its `origin_of(x)`.
    ok_std(
        "def first[T: Iterable](ref xs: T):\n    var it: T.IteratorType[origin_of(xs)] = xs.__iter__()\n    _ = it^\n",
    );
}

#[test]
fn struct_origin_keyword_after_a_pack_binds_its_declared_slot() {
    // A struct's origin binders bind against its checked list, where a
    // pack's implicit list binder shifts every later slot: `o=` after
    // `*Ts` binds `o`'s slot, and its declared mutability judges the
    // argument, as at the pin.
    const P: &str = "struct P[*Ts: AnyType, o: ImmOrigin]:\n    var p: Pointer[Int, Self.o]\n\n    def __init__(out self, p: Pointer[Int, Self.o]):\n        self.p = p\n\n";
    ok_std(&format!(
        "{P}def main():\n    var x = 3\n    var q = P[Int, String, o=origin_of(x)](Pointer(to=x))\n    print(q.p[])\n"
    ));
    let error = err_std(
        "struct M[*Ts: AnyType, o: MutOrigin]:\n    var n: Int\n\n    def __init__(out self, n: Int):\n        self.n = n\n\ndef show(x: Int):\n    var m = M[Int, o=origin_of(x)](5)\n    print(m.n)\n\ndef main():\n    show(1)\n",
    );
    assert!(
        matches!(&error, TypeError::ParamListConversion { param, from, to }
            if param == "o" && from == "ImmOrigin" && to == "MutOrigin"),
        "got {error:?}"
    );
}

#[test]
fn symbolic_origin_pointer_write_is_judged_per_binding() {
    // A pointer field whose origin binder has symbolic mutability
    // (`Origin[mut=m]`) resolves the binder through the holder's
    // construction-time origins: a mutable source writes through, an
    // immutable one rejects, as upstream judges the binder per instantiation.
    const P: &str = "@fieldwise_init\nstruct P[m: Bool, //, o: Origin[mut=m]]:\n    var src: Pointer[List[Int], Self.o]\n\n";
    ok(&format!(
        "{P}def main():\n    var xs = List[Int]()\n    xs.append(7)\n    var p = P(Pointer(to=xs))\n    p.src[][0] = 9\n    print(xs[0])\n"
    ));
    let error = err(&format!(
        "{P}def show(xs: List[Int]):\n    var p = P(Pointer(to=xs))\n    p.src[][0] = 9\n\ndef main():\n    var xs = List[Int]()\n    xs.append(7)\n    show(xs)\n"
    ));
    assert!(
        matches!(&error, TypeError::ImmutableBinding(_)),
        "got {error:?}"
    );
}

#[test]
fn symbolic_origin_pointer_write_rejects_in_the_generic_body() {
    // Upstream never accepts the write inside the generic body, whatever
    // the instantiation: `m` is not provably True there.
    let error = err(
        "struct View[m: Bool, //, o: Origin[mut=m]]:\n    var src: Pointer[List[Int], Self.o]\n\n    def __init__(out self, ref[Self.o] xs: List[Int]):\n        self.src = Pointer(to=xs)\n\n    def put(mut self, x: Int):\n        self.src[][0] = x\n\ndef main():\n    var data = List[Int]()\n    data.append(7)\n    var v = View(data)\n    v.put(9)\n",
    );
    assert!(
        matches!(&error, TypeError::ImmutableBinding(_)),
        "got {error:?}"
    );
}

#[test]
fn imm_origin_cast_binder_rejects_pointer_write() {
    // `Cell[ImmOrigin(origin_of(xs))]` binds the binder immutably whatever
    // `xs` allows; the binding keeps the cast for its writes, reads stay fine.
    const C: &str = "@fieldwise_init\nstruct Cell[m: Bool, //, o: Origin[mut=m]]:\n    var src: Pointer[List[Int], Self.o]\n\ndef main():\n    var xs = List[Int]()\n    xs.append(7)\n    var c = Cell[ImmOrigin(origin_of(xs))](Pointer(to=xs))\n";
    ok(&format!("{C}    print(c.src[][0])\n"));
    let error = err(&format!("{C}    c.src[][0] = 9\n"));
    assert!(
        matches!(&error, TypeError::ImmutableBinding(_)),
        "got {error:?}"
    );
}

#[test]
fn call_result_pointer_write_is_judged_by_the_callee_binding() {
    // A view a call returns binds its origin slot through the callee's
    // return contract (`-> P[origin_of(xs)]`) with the callee's own
    // capability: a `mut` parameter writes through, a read one rejects
    // whatever the caller's `var` allows — through the temporary and through
    // a local bound from it alike.
    const P: &str = "@fieldwise_init\nstruct P[m: Bool, //, o: Origin[mut=m]]:\n    var src: Pointer[List[Int], Self.o]\n\n";
    ok(&format!(
        "{P}def make(mut xs: List[Int]) -> P[origin_of(xs)]:\n    return P(Pointer(to=xs))\n\ndef main():\n    var xs = List[Int]()\n    xs.append(7)\n    make(xs).src[][0] = 9\n    var p = make(xs)\n    p.src[][0] = 10\n    print(xs[0])\n"
    ));
    let error = err(&format!(
        "{P}def make(xs: List[Int]) -> P[origin_of(xs)]:\n    return P(Pointer(to=xs))\n\ndef main():\n    var xs = List[Int]()\n    xs.append(7)\n    make(xs).src[][0] = 9\n"
    ));
    assert!(
        matches!(&error, TypeError::ImmutableBinding(_)),
        "got {error:?}"
    );
}

#[test]
fn imm_origin_cast_binder_survives_a_field_chain() {
    // The cast recorded on a nested construction is found under its field:
    // `w.cell` resolves `Wrap(Cell[ImmOrigin(…)](…))`'s cast, so the write
    // rejects while the read stays fine.
    const W: &str = "@fieldwise_init\nstruct Cell[m: Bool, //, o: Origin[mut=m]]:\n    var src: Pointer[List[Int], Self.o]\n\n@fieldwise_init\nstruct Wrap[m: Bool, //, o: Origin[mut=m]]:\n    var cell: Cell[Self.o]\n\ndef main():\n    var xs = List[Int]()\n    xs.append(7)\n    var w = Wrap(Cell[ImmOrigin(origin_of(xs))](Pointer(to=xs)))\n";
    ok(&format!("{W}    print(w.cell.src[][0])\n"));
    let error = err(&format!("{W}    w.cell.src[][0] = 1\n"));
    assert!(
        matches!(&error, TypeError::ImmutableBinding(_)),
        "got {error:?}"
    );
}

#[test]
fn struct_declarations_resolve_order_independently() {
    // Signatures (fields, member types, method signatures) register for every
    // top-level struct before any body checks, so same-module declarations may
    // reference each other in either order — including mutually, as an
    // iterator holding `ref[o] Container` declared above its container.
    ok_std(
        "@fieldwise_init\nstruct Holder:\n    var b: Bin\n\n@fieldwise_init\nstruct Bin(Copyable, Movable):\n    var n: Int\n\ndef main():\n    var h = Holder(Bin(3))\n    print(h.b.n)\n",
    );
    ok_std(
        "struct A:\n    var n: Int\n\n    def __init__(out self):\n        self.n = 1\n\n    def make(self) -> Int:\n        var b = B(2)\n        return b.n + self.n\n\n@fieldwise_init\nstruct B:\n    var n: Int\n\ndef main():\n    print(A().make())\n",
    );
}

#[test]
fn rejects_by_value_struct_self_containment() {
    // Order-independent shells would otherwise let a struct contain itself (or
    // a mutual peer) by value; only reference or pointer indirection breaks
    // the infinite layout.
    let direct = err("struct S:\n    var s: S\n");
    assert!(
        matches!(&direct, TypeError::Unsupported(message) if message.contains("cannot contain itself by value")),
        "got {direct:?}"
    );
    let mutual = err(
        "@fieldwise_init\nstruct A:\n    var b: B\n\n@fieldwise_init\nstruct B:\n    var a: A\n",
    );
    assert!(
        matches!(&mutual, TypeError::Unsupported(message) if message.contains("cannot contain itself by value")),
        "got {mutual:?}"
    );
}

#[test]
fn rejects_self_param_naming_unknown_parameter() {
    let e = err(
        "@fieldwise_init\nstruct Box[T: Copyable & Movable & Deinitable]:\n    var v: Self.U\n",
    );
    assert_eq!(e, TypeError::UnknownSelfParam("U".into()));
}

#[test]
fn rejects_uninferable_type_parameter() {
    // `T` is not mentioned by any field, so a construction can't solve it (there
    // is no explicit `Phantom[Int](...)` syntax to supply it).
    let e = err(
        "@fieldwise_init\nstruct Phantom[T: AnyType]:\n    var x: Int\n\nvar p: Phantom[Int] = Phantom(1)\n",
    );
    assert!(
        matches!(&e, TypeError::CannotInferTypeParam { param, .. } if param == "T"),
        "got {e:?}"
    );
}

#[test]
fn rejects_duplicate_type_parameter_names() {
    let e = err("def f[T: AnyType, T: AnyType](x: T) -> T:\n    return x\n");
    assert_eq!(e, TypeError::Redeclaration("T".into()));
}

// --- Traits (Phase 1b) ---

/// A `Quackable` trait, a conforming `Duck`, and a bounded generic function.
const QUACK: &str = "trait Quackable:\n    def quack(self) -> String:\n        ...\n\n@fieldwise_init\nstruct Duck(Quackable):\n    var name: String\n\n    def quack(self) -> String:\n        return \"Quack\"\n\ndef make_it_quack[T: Quackable](x: T) -> String:\n    return x.quack()\n";

#[test]
fn accepts_trait_conformance_and_bounded_call() {
    ok_std(&format!(
        "{QUACK}var d: Duck = Duck(\"Donald\")\nvar s: String = make_it_quack(d)\n"
    ));
}

#[test]
fn accepts_self_type_in_trait_requirement() {
    ok_std(
        "trait Eq2:\n    def same(self, other: Self) -> Bool:\n        ...\n\n@fieldwise_init\nstruct P(Eq2):\n    var x: Int\n\n    def same(self, other: Self) -> Bool:\n        return self.x == other.x\n\nvar a: P = P(1)\nvar r: Bool = a.same(P(2))\n",
    );
}

#[test]
fn accepts_calling_bound_trait_method_on_type_parameter() {
    // Inside `make_it_quack`, `x: T` with `T: Quackable` can call `quack()`.
    ok_std(QUACK);
}

#[test]
fn accepts_trait_receiver_convention_requirements() {
    ok_std(
        "trait Bumpable:\n    def bump(mut self):\n        ...\n\n@fieldwise_init\nstruct Counter(Bumpable):\n    var n: Int\n\n    def bump(mut self):\n        self.n = self.n + 1\n\ndef inc[T: Bumpable](mut x: T):\n    x.bump()\n",
    );
    ok_std(
        "trait Consumable:\n    def consume(var self):\n        ...\n\n@fieldwise_init\nstruct Box(Consumable):\n    var n: Int\n\n    def consume(var self):\n        pass\n",
    );
}

#[test]
fn rejects_assignment_to_immutable_parameter_but_allows_mut_parameter() {
    let e = err_std("def f(a: Int):\n    a = a + 1\n");
    assert_eq!(e, TypeError::ImmutableBinding("a".into()));

    ok_std("def f(mut a: Int):\n    a = a + 1\n");
}

#[test]
fn rejects_transfer_out_of_read_parameter_but_allows_owned_and_trivial() {
    let e = err_std("def f(x: String) -> String:\n    return x^\n");
    assert_eq!(e, TypeError::ImmutableTransfer("x".into()));
    let e = err_std("def f[T: Movable](x: T) -> T:\n    return x^\n");
    assert_eq!(e, TypeError::ImmutableTransfer("x".into()));
    let e = err_std(
        "@fieldwise_init\nstruct Box(Movable):\n    var s: String\n\n    \
         def take(self) -> String:\n        return self.s^\n",
    );
    assert_eq!(e, TypeError::ImmutableTransfer("self".into()));

    ok_std("def f(var x: String) -> String:\n    return x^\n");
    // A trivial register value transfers as a copy.
    ok_std("def f(x: Int, b: Bool) -> Int:\n    var c = b^\n    return x^\n");
    ok_std(
        "@fieldwise_init\nstruct Pair(Movable):\n    var a: Int\n\n    \
         def first(self) -> Int:\n        return self.a^\n",
    );
}

#[test]
fn every_ref_declaration_reads_through_its_name() {
    // A `ref` local, a `ref` destructuring leaf, a borrowing loop target,
    // and a capture of a `ref` local each read and write their referent:
    // the declaration makes the name an lvalue of the referent.
    ok_std(
        "def main():\n    var x = 1\n    ref r = x\n    r += 1\n    r = 5\n    \
         var y: Int = r\n    var t = (1, 2)\n    ref (a, b) = t\n    var c: Int = a + b\n    \
         var xs = [1, 2]\n    for ref e in xs:\n        e += y + c\n    \
         def show() {r}:\n        var z: Int = r\n        print(z)\n    show()\n",
    );
}

#[test]
fn owned_value_binder_transfers_but_cannot_be_assigned() {
    // A binder neither `var` nor `ref` over an owned `__next__` result owns
    // the element immutably, as upstream's bind pattern: `^` moves it out.
    ok_std("def f(var xs: List[String]) -> List[String]:\n    return [x^ for x in xs^]\n");
    ok_std(
        "def f(var xs: List[String]) -> String:\n    for x in xs^:\n        return x^\n    return \"\"\n",
    );
    let e = err_std("def f(var xs: List[String]):\n    for x in xs^:\n        x = String()\n");
    assert_eq!(e, TypeError::ImmutableBinding("x".into()));
}

#[test]
fn transfer_needs_a_tracked_root_and_no_indirect_capture() {
    for source in [
        "def f(mut s: String) -> String:\n    ref r = s\n    return r^\n",
        "def f(xs: List[String]) -> String:\n    for x in xs:\n        return x^\n    return \"\"\n",
        "def f(mut xs: List[String]) -> String:\n    return xs[0]^\n",
        "def f(var xs: List[String]) -> String:\n    for ref x in xs^:\n        return x^\n    return \"\"\n",
    ] {
        assert_eq!(err_std(source), TypeError::UntrackedTransfer, "{source}");
    }
    let e = err_std(
        "def f() -> String:\n    var s = String(\"a\")\n    def inner() {mut s} -> String:\n        \
         var r = s^\n        s = String(\"b\")\n        return r^\n    return inner()\n",
    );
    assert_eq!(e, TypeError::IndirectTransfer);

    // A `var` loop binder, a trivial element, a `ref` parameter over a
    // mutable origin, and a by-value subscript all transfer.
    ok_std(
        "def f(xs: List[String]) -> String:\n    for var x in xs:\n        return x^\n    return \"\"\n",
    );
    ok_std("def f(mut xs: List[Int]) -> Int:\n    return xs[0]^\n");
    ok_std(
        "def f[o: MutOrigin](ref[o] s: String) -> String:\n    var r = s^\n    \
         s = String(\"z\")\n    return r^\n",
    );
}

#[test]
fn static_var_parameter_demands_implicit_copy_of_a_place() {
    let declarations = "struct P:\n    @staticmethod\n    def take(var xs: List[Int]) -> Int:\n        return len(xs)\n\n";
    let rejected = err_std(&format!(
        "{declarations}def main():\n    var xs: List[Int] = [1]\n    print(P.take(xs))\n"
    ));
    assert!(
        matches!(&rejected, TypeError::ImplicitCopy { context, transferable: true, .. } if context == "argument 1 to method 'take'"),
        "got {rejected:?}"
    );
    let generic = "struct Box[T: Copyable & Deinitable]:\n    var item: Self.T\n\n    @staticmethod\n    def keep(var v: Self.T) -> Int:\n        return 1\n\n    def via_static(self) -> Int:\n        return Box.keep(self.item)\n";
    let rejected = err_std(generic);
    assert!(
        matches!(&rejected, TypeError::ImplicitCopy { ty, .. } if ty == "T"),
        "got {rejected:?}"
    );
    ok_std(&format!(
        "{declarations}def main():\n    var xs: List[Int] = [1]\n    print(P.take(xs.copy()))\n    print(P.take(xs=xs^))\n"
    ));
}

#[test]
fn rejects_trait_receiver_convention_mismatch() {
    let e = err(
        "trait Bumpable:\n    def bump(mut self):\n        ...\n\n@fieldwise_init\nstruct Counter(Bumpable):\n    var n: Int\n\n    def bump(self):\n        pass\n",
    );
    assert!(
        matches!(e, TypeError::TraitMethodMismatch { .. }),
        "got {e:?}"
    );
}

#[test]
fn rejects_argument_not_conforming_to_bound() {
    let e = err_std(&format!(
        "{QUACK}@fieldwise_init\nstruct Cat:\n    var n: Int\n\nvar s: String = make_it_quack(Cat(1))\n"
    ));
    assert!(
        matches!(&e, TypeError::TraitNotSatisfied { trait_name, .. } if trait_name == "Quackable"),
        "got {e:?}"
    );
}

#[test]
fn rejects_struct_missing_a_required_trait_method() {
    let e = err_std(
        "trait Quackable:\n    def quack(self) -> String:\n        ...\n\n@fieldwise_init\nstruct Duck(Quackable):\n    var name: String\n",
    );
    assert!(
        matches!(&e, TypeError::MissingTraitMethod { method, .. } if method == "quack"),
        "got {e:?}"
    );
}

#[test]
fn rejects_struct_with_mismatched_trait_method_signature() {
    // `quack` returns Int, but the trait requires it to return String.
    let e = err_std(
        "trait Quackable:\n    def quack(self) -> String:\n        ...\n\n@fieldwise_init\nstruct Duck(Quackable):\n    var name: String\n\n    def quack(self) -> Int:\n        return 1\n",
    );
    assert!(
        matches!(e, TypeError::TraitMethodMismatch { .. }),
        "got {e:?}"
    );
}

#[test]
fn copyable_reference_next_refines_a_value_requirement() {
    ok(
        "trait IteratorContract:\n    comptime Element: Movable\n    def __next__(mut self) -> Self.Element: ...\n\n@fieldwise_init\nstruct IntIterator(IteratorContract):\n    comptime Element = Int\n    var value: Int\n    def __next__(mut self) -> ref[origin_of(self.value)] Int:\n        return self.value\n",
    );

    // The rule is Copyable, not the stronger ImplicitlyCopyable contract.
    ok(
        "trait IteratorContract:\n    comptime Element: Movable\n    def __next__(mut self) -> Self.Element: ...\n\n@fieldwise_init\nstruct Box(Copyable, Movable):\n    var value: Int\n\n@fieldwise_init\nstruct BoxIterator(IteratorContract):\n    comptime Element = Box\n    var value: Box\n    def __next__(mut self) -> ref[origin_of(self.value)] Box:\n        return self.value\n",
    );

    // A conditional generic conformance supplies the Copyable proof while the
    // iterator template is still symbolic.
    ok(
        "trait IteratorContract:\n    comptime Element: Movable\n    def __next__(mut self) -> Self.Element: ...\n\n@fieldwise_init\nstruct GenericIterator[T: Movable & Deinitable](\n    IteratorContract where conforms_to(T, Copyable)\n):\n    comptime Element = Self.T\n    var value: Self.T\n    def __next__(mut self) -> ref[origin_of(self.value)] Self.T where conforms_to(Self.T, Copyable):\n        return self.value\n",
    );
}

#[test]
fn reference_next_refinement_rejects_noncopyable_or_mismatched_referents() {
    let noncopyable = err(
        "trait IteratorContract:\n    comptime Element: Movable\n    def __next__(mut self) -> Self.Element: ...\n\n@fieldwise_init\nstruct Token(Movable):\n    var value: Int\n\n@fieldwise_init\nstruct TokenIterator(IteratorContract):\n    comptime Element = Token\n    var value: Token\n    def __next__(mut self) -> ref[origin_of(self.value)] Token:\n        return self.value\n",
    );
    assert!(matches!(
        noncopyable,
        TypeError::TraitMethodMismatch { method, .. } if method == "__next__"
    ));

    let unsatisfied_conditional = err(
        "trait IteratorContract:\n    comptime Element: Movable\n    def __next__(mut self) -> Self.Element: ...\n\n@fieldwise_init\nstruct NeverCopyable(Copyable where False, Movable):\n    var value: Int\n\n@fieldwise_init\nstruct ConditionalIterator(IteratorContract):\n    comptime Element = NeverCopyable\n    var value: NeverCopyable\n    def __next__(mut self) -> ref[origin_of(self.value)] NeverCopyable:\n        return self.value\n",
    );
    assert!(
        matches!(
            &unsatisfied_conditional,
            TypeError::TraitMethodMismatch { method, .. } if method == "__next__"
        ),
        "got {unsatisfied_conditional:?}"
    );

    let unavailable_copy_initializer = err(
        "trait IteratorContract:\n    comptime Element: Movable\n    def __next__(mut self) -> Self.Element: ...\n\nstruct UnavailableCopy(Movable):\n    var value: Int\n    def __init__(out self, value: Int):\n        self.value = value\n    def __init__(out self, *, copy: Self) where False:\n        self.value = copy.value\n\n@fieldwise_init\nstruct UnavailableCopyIterator(IteratorContract):\n    comptime Element = UnavailableCopy\n    var value: UnavailableCopy\n    def __next__(mut self) -> ref[origin_of(self.value)] UnavailableCopy:\n        return self.value\n",
    );
    assert!(matches!(
        unavailable_copy_initializer,
        TypeError::TraitMethodMismatch { ref method, .. } if method == "__next__"
    ));

    let mismatched = err(
        "trait IteratorContract:\n    comptime Element: Movable\n    def __next__(mut self) -> Self.Element: ...\n\n@fieldwise_init\nstruct BadIterator(IteratorContract):\n    comptime Element = Int\n    var value: Bool\n    def __next__(mut self) -> ref[origin_of(self.value)] Bool:\n        return self.value\n",
    );
    assert!(matches!(
        mismatched,
        TypeError::TraitMethodMismatch { ref method, .. } if method == "__next__"
    ));
}

#[test]
fn value_next_cannot_refine_a_reference_requirement() {
    let error = err_std(
        "trait ReferenceIteratorContract:\n    def __next__(mut self) -> ref[MutUnsafeAnyOrigin] Int: ...\n\n@fieldwise_init\nstruct ValueIterator(ReferenceIteratorContract):\n    var value: Int\n    def __next__(mut self) -> Int:\n        return self.value\n",
    );
    assert!(matches!(
        error,
        TypeError::TraitMethodMismatch { ref method, .. } if method == "__next__"
    ));
}

#[test]
fn a_registered_iterator_trait_is_not_a_shallow_builtin_marker() {
    let error = err(
        "trait Iterator:\n    comptime Element: Movable\n    def __next__(mut self) -> Self.Element: ...\n\n@fieldwise_init\nstruct MissingNext(Iterator):\n    comptime Element = Int\n    var value: Int\n",
    );
    assert!(matches!(
        error,
        TypeError::MissingTraitMethod { ref trait_name, ref method, .. }
            if trait_name == "Iterator" && method == "__next__"
    ));
}

#[test]
fn a_raising_iter_runs_and_an_iter_result_without_next_is_rejected() {
    let iterator = "@fieldwise_init\nstruct It(Iterator):\n    comptime Element = Int\n    var n: Int\n    def __next__(mut self) raises StopIteration -> Int:\n        raise StopIteration()\n\n";
    ok_std(&format!(
        "{iterator}struct Bad:\n    def __init__(out self):\n        pass\n    def __iter__(ref self) raises -> It:\n        raise Error(\"bad\")\n\ndef main() raises:\n    for x in Bad():\n        print(x)\n"
    ));
    let error = err_std(&format!(
        "{iterator}@fieldwise_init\nstruct Mid(Copyable):\n    var z: Int\n    def __iter__(ref self) raises -> It:\n        raise Error(\"mid\")\n\nstruct Top:\n    def __init__(out self):\n        pass\n    def __iter__(ref self) -> Mid:\n        return Mid(0)\n\ndef main() raises:\n    for x in Top():\n        print(x)\n"
    ));
    // `Mid` is no iterator: its own `__iter__` is not chained, and the pin
    // rejects it as not conforming to `Iterable`.
    assert!(
        matches!(&error, TypeError::TypeMismatch { context, .. } if context == "__iter__ return type"),
        "{error:?}"
    );
}

#[test]
fn trait_method_requirements_preserve_and_enforce_raises_effects() {
    let declarations = "trait Fallible:\n    def run(self) raises -> Int: ...\n\n@fieldwise_init\nstruct Failure(Fallible):\n    var code: Int\n    def run(self) raises -> Int:\n        raise \"failed\"\n        return self.code\n";

    ok_std(&format!(
        "{declarations}\ndef invoke[T: Fallible](value: T) raises -> Int:\n    return value.run()\n"
    ));
    assert!(matches!(
        err_std(&format!(
            "{declarations}\ndef invoke[T: Fallible](value: T) -> Int:\n    return value.run()\n"
        )),
        TypeError::UnhandledRaise(_)
    ));
}

#[test]
fn bounded_trait_overloads_select_the_matching_effect_contract() {
    let declarations = "trait Picks:\n    def pick(self, value: Int) -> Int: ...\n    def pick(self, value: StringLiteral) raises -> Int: ...\n";

    ok_std(&format!(
        "{declarations}\ndef safe[T: Picks](value: T) -> Int:\n    return value.pick(7)\n\ndef fallible[T: Picks](value: T) raises -> Int:\n    return value.pick(\"boom\")\n"
    ));
    assert!(matches!(
        err_std(&format!(
            "{declarations}\ndef unsafe[T: Picks](value: T) -> Int:\n    return value.pick(\"boom\")\n"
        )),
        TypeError::UnhandledRaise(_)
    ));
}

#[test]
fn trait_method_conformance_may_narrow_but_not_widen_effects() {
    ok(
        "trait Fallible:\n    def run(self) raises -> Int: ...\n\n@fieldwise_init\nstruct Safe(Fallible):\n    var value: Int\n    def run(self) -> Int:\n        return self.value\n",
    );

    let error = err_std(
        "trait Infallible:\n    def run(self) -> Int: ...\n\n@fieldwise_init\nstruct Unsafe(Infallible):\n    var value: Int\n    def run(self) raises -> Int:\n        raise \"failed\"\n        return self.value\n",
    );
    assert!(matches!(error, TypeError::TraitMethodMismatch { .. }));
}

#[test]
fn a_witness_defaults_apart_from_its_requirement() {
    // A call through the bound runs the requirement's default in current
    // Mojo, which the call takes from the requirement's declaration, so a
    // witness may default differently, or not at all, and still conform.
    let requirement = "trait Scaler:\n    def scale(self, value: Int, factor: Int = -2) -> Int: ...\n\n@fieldwise_init\nstruct Twice(Scaler):\n    var base: Int\n";
    for witness in ["factor: Int = -2", "factor: Int = 7", "factor: Int"] {
        ok_std(&format!(
            "{requirement}    def scale(self, value: Int, {witness}) -> Int:\n        return value * factor\n"
        ));
    }
    ok_std(
        "trait Scaler:\n    def scale(self, value: Int, factor: Int) -> Int: ...\n\n@fieldwise_init\nstruct Twice(Scaler):\n    var base: Int\n    def scale(self, value: Int, factor: Int = 3) -> Int:\n        return value * factor\n",
    );

    // A module constant, declared before or after the trait, folds to the
    // value it names in the trait's scope.
    for default in ["TWO", "-TWO * 3 + LATER", "FLAG"] {
        ok_std(&format!(
            "comptime TWO = 2\ncomptime FLAG = True\n\ntrait Scaler:\n    def scale(self, value: Int, factor: {} = {default}) -> Int: ...\n\ncomptime LATER = 1\n",
            if default == "FLAG" { "Bool" } else { "Int" }
        ));
    }

    // A default may read the method's own value parameters, beside module
    // constants, and call a function, as an ordinary default may: the
    // requirement's declaration lifts it.
    ok_std(
        "comptime TWO = 2\n\ntrait Scaler:\n    def scale[n: Int](self, value: Int, factor: Int = n * TWO - 1) -> Int: ...\n",
    );
    ok_std(
        "def triple(x: Int) -> Int:\n    return x * 3\n\ntrait Scaler:\n    def scale(self, value: Int, factor: Int = triple(2) + String(\"ab\").byte_length()) -> Int: ...\n",
    );

    // `Self` and a type parameter read in a default are the call's, as at
    // the pin: a call through the bound binds them.
    for default in ["T.K", "Self.K"] {
        ok_std(&format!(
            "trait HasK:\n    comptime K: Int\n\ntrait Scaler(HasK):\n    def scale[T: HasK](self, value: Int, factor: Int = {default}) -> Int: ...\n"
        ));
    }
}

#[test]
fn a_collector_requirement_dispatches_through_its_bound() {
    // A requirement may declare a `*args` collector; the witness may
    // rename it, since a collector is never bound by name.
    ok(
        "trait Summer:\n    def sum(self, *xs: Int, scale: Int = 10) -> Int: ...\n\n@fieldwise_init\nstruct A(Summer):\n    var base: Int\n    def sum(self, *ys: Int, scale: Int = 1) -> Int:\n        return scale\n\ndef go[T: Summer](t: T) -> Int:\n    return t.sum(1, 2, 3, scale=2)\n",
    );
}

#[test]
fn a_collector_requirement_rejects_a_witness_without_it() {
    let requirement = "trait Summer:\n    def sum(self, *xs: Int) -> Int: ...\n\n@fieldwise_init\nstruct A(Summer):\n    var base: Int\n";
    for witness in ["x: Int", "var *xs: Int"] {
        let error = err(&format!(
            "{requirement}    def sum(self, {witness}) -> Int:\n        return 0\n"
        ));
        assert!(
            matches!(error, TypeError::TraitMethodMismatch { .. }),
            "{witness}: {error}"
        );
    }
}

#[test]
fn typed_trait_method_effects_reject_a_wider_error_family() {
    ok_std(
        "@fieldwise_init\nstruct ValidationError:\n    var reason: String\n\ntrait Validates:\n    def validate(self) raises ValidationError -> Int: ...\n\n@fieldwise_init\nstruct Validator(Validates):\n    var value: Int\n    def validate(self) raises ValidationError -> Int:\n        raise ValidationError(\"bad\")\n        return self.value\n",
    );

    let error = err_std(
        "@fieldwise_init\nstruct ValidationError:\n    var reason: String\n\ntrait Validates:\n    def validate(self) raises ValidationError -> Int: ...\n\n@fieldwise_init\nstruct Validator(Validates):\n    var value: Int\n    def validate(self) raises -> Int:\n        raise \"bad\"\n        return self.value\n",
    );
    assert!(matches!(error, TypeError::TraitMethodMismatch { .. }));

    let error = err_std(
        "@fieldwise_init\nstruct ValidationError:\n    var reason: String\n\ntrait Fallible:\n    def run(self) raises -> Int: ...\n\n@fieldwise_init\nstruct Typed(Fallible):\n    var value: Int\n    def run(self) raises ValidationError -> Int:\n        raise ValidationError(\"bad\")\n        return self.value\n",
    );
    assert!(matches!(error, TypeError::TraitMethodMismatch { .. }));
}

#[test]
fn typed_call_effects_require_the_same_enclosing_error_type() {
    let declarations = "@fieldwise_init\nstruct ValidationError:\n    var reason: String\n\ndef validate() raises ValidationError -> Int:\n    raise ValidationError(\"bad\")\n    return 0\n";
    ok_std(&format!(
        "{declarations}\ndef caller() raises ValidationError -> Int:\n    return validate()\n"
    ));
    assert!(matches!(
        err_std(&format!(
            "{declarations}\ndef caller() raises -> Int:\n    return validate()\n"
        )),
        TypeError::RaiseTypeMismatch { .. }
    ));
}

#[test]
fn accepts_trait_comptime_type_member_conformance() {
    ok(
        "trait HasElement:\n    comptime Element: AnyType\n\n@fieldwise_init\nstruct Box[T: Movable & Deinitable](HasElement):\n    comptime Element = Self.T\n    var value: Self.T\n",
    );
}

#[test]
fn accepts_trait_comptime_value_member_conformance() {
    ok(
        "trait Fixed:\n    comptime size: Int\n\n@fieldwise_init\nstruct Buffer[n: Int](Fixed):\n    comptime size = Self.n\n    var tag: Int\n",
    );
}

#[test]
fn rejects_missing_trait_comptime_member() {
    let e = err(
        "trait HasElement:\n    comptime Element: AnyType\n\n@fieldwise_init\nstruct Box[T: Movable & Deinitable](HasElement):\n    var value: Self.T\n",
    );
    assert!(
        matches!(
            &e,
            TypeError::MissingTraitComptimeMember { member, .. } if member == "Element"
        ),
        "got {e:?}"
    );
}

#[test]
fn rejects_trait_comptime_member_kind_mismatch() {
    let e = err(
        "trait HasElement:\n    comptime Element: AnyType\n\n@fieldwise_init\nstruct Box(HasElement):\n    comptime Element = 1\n    var value: Int\n",
    );
    assert!(
        matches!(
            &e,
            TypeError::TraitComptimeMemberMismatch { member, .. } if member == "Element"
        ),
        "got {e:?}"
    );
}

#[test]
fn rejects_associated_value_in_type_position() {
    let e = err(
        "trait Fixed:\n    comptime size: Int\n\ndef bad[C: Fixed](c: C) -> C.size:\n    return 0\n",
    );
    assert!(
        matches!(
            &e,
            TypeError::NoSuchAssociatedType { member, .. } if member == "size"
        ),
        "got {e:?}"
    );
}

#[test]
fn reads_value_members_of_types_at_run_time() {
    let has_k = "trait HasK:\n    comptime K: Int\n\n@fieldwise_init\nstruct A(HasK):\n    comptime K = 7\n\n";
    ok(&format!(
        "{has_k}def read[T: HasK]() -> Int:\n    return T.K\n"
    ));
    ok(&format!(
        "{has_k}struct S[T: HasK]:\n    def __init__(out self):\n        pass\n\n    def f(self) -> Int:\n        return Self.T.K\n"
    ));
    ok(&format!(
        "{has_k}def main():\n    var x: Int = A.K\n    print(x)\n"
    ));
    ok(
        "struct S[n: Int]:\n    comptime K = Self.n * 2\n\n    def __init__(out self):\n        pass\n\n    def f(self) -> Int:\n        return Self.K\n",
    );
}

#[test]
fn rejects_value_member_the_bound_does_not_require() {
    let e = err("trait HasK:\n    comptime K: Int\n\ndef read[T: HasK]():\n    print(T.Z)\n");
    assert!(
        matches!(
            &e,
            TypeError::NoTraitAttribute { trait_name, attribute }
                if trait_name == "HasK" && attribute == "Z"
        ),
        "got {e:?}"
    );
}

#[test]
fn composes_inherited_associated_type_bounds() {
    ok(
        "trait HasElement:\n    comptime Element: AnyType\n\ntrait HasCopyableElement:\n    comptime Element: Copyable\n\ntrait Collection(HasElement, HasCopyableElement):\n    def size(self) -> Int: ...\n\n@fieldwise_init\nstruct IntCollection(Collection):\n    comptime Element = Int\n    var value: Int\n    def size(self) -> Int:\n        return 1\n",
    );
}

#[test]
fn checks_composed_associated_type_bounds() {
    ok_std(
        "trait Container:\n    comptime Element: Writable & Copyable & Deinitable\n\n@fieldwise_init\nstruct IntContainer(Container):\n    comptime Element = Int\n    var value: Int\n",
    );

    let e = err_std(
        "trait Container:\n    comptime Element: Writable & Copyable\n\n@fieldwise_init\nstruct Opaque:\n    var value: Int\n\n@fieldwise_init\nstruct Bad(Container):\n    comptime Element = Opaque\n    var value: Opaque\n",
    );
    assert!(matches!(
        e,
        TypeError::TraitComptimeMemberMismatch { member, .. } if member == "Element"
    ));
}

#[test]
fn rejects_conflicting_inherited_associated_member_kinds() {
    let e = err(
        "trait TypeMember:\n    comptime Item: AnyType\n\ntrait ValueMember:\n    comptime Item: Int\n\ntrait Invalid(TypeMember, ValueMember):\n    def marker(self): ...\n",
    );
    assert!(matches!(
        e,
        TypeError::InvalidRedefinition { name, found, expected }
            if name == "Item" && found == "AnyType" && expected == "Int"
    ));
}

#[test]
fn merges_restated_parameterized_requirements_by_their_generator_types() {
    ok(
        "trait HasM:\n    comptime M[k: Int]: Int\n    comptime T[k: Int]: AnyType\n\ntrait MoreM(HasM):\n    comptime M[k: Int]: Int\n    comptime T[k: Int]: AnyType\n",
    );
    let e = err(
        "trait HasT:\n    comptime T[k: Int]: AnyType\n\ntrait MoreT(HasT):\n    comptime T[j: Int]: AnyType\n",
    );
    assert!(matches!(
        e,
        TypeError::InvalidRedefinition { name, found, expected }
            if name == "T"
                && found == "__generator_type[k: Int] AnyType"
                && expected == "__generator_type[j: Int] AnyType"
    ));
}

#[test]
fn applies_conditional_conformance_after_specialization() {
    ok_std(
        "@fieldwise_init\nstruct Wrapper[T: Movable & Deinitable](Writable where conforms_to(T, Writable)):\n    var value: Self.T\n\ndef accept[T: Writable](value: T):\n    pass\n\ndef main():\n    accept(Wrapper[Int](1))\n",
    );

    let e = err_std(
        "@fieldwise_init\nstruct Opaque:\n    pass\n\n@fieldwise_init\nstruct Wrapper[T: Movable & Deinitable](Writable where conforms_to(T, Writable)):\n    var value: Self.T\n\ndef accept[T: Writable](value: T):\n    pass\n\ndef main():\n    accept(Wrapper[Opaque](Opaque()))\n",
    );
    assert!(
        matches!(&e, TypeError::TraitNotSatisfied { trait_name, .. } if trait_name == "Writable"),
        "got {e:?}"
    );
}

#[test]
fn conditional_conformance_accepts_value_predicates() {
    ok_std(
        "@fieldwise_init\nstruct Window[size: Int](Writable where size > 0):\n    var value: Int\n\ndef accept[T: Writable](value: T):\n    pass\n\ndef main():\n    accept(Window[1](4))\n",
    );
    let e = err_std(
        "@fieldwise_init\nstruct Window[size: Int](Writable where size > 0):\n    var value: Int\n\ndef accept[T: Writable](value: T):\n    pass\n\ndef main():\n    accept(Window[0](4))\n",
    );
    assert!(matches!(
        e,
        TypeError::TraitNotSatisfied { trait_name, .. } if trait_name == "Writable"
    ));
}

#[test]
fn rejects_method_not_required_by_any_bound() {
    // `waddle` is not required by `Quackable`, so it can't be called on a `T`.
    let e = err_std(
        "trait Quackable:\n    def quack(self) -> String:\n        ...\n\ndef f[T: Quackable](x: T) -> String:\n    return x.waddle()\n",
    );
    assert!(matches!(e, TypeError::NoSuchMethod { .. }), "got {e:?}");
}

#[test]
fn rejects_unknown_trait_in_conformance_list() {
    let e = err("@fieldwise_init\nstruct D(Bogus):\n    var n: Int\n");
    assert_eq!(e, TypeError::UnknownTrait("Bogus".into()));
}

#[test]
fn rejects_the_removed_implicitly_deletable_spelling() {
    // The pin no longer knows `ImplicitlyDeletable` in either position.
    let e = err("struct Handle(Movable, ImplicitlyDeletable where False):\n    var id: Int\n");
    assert_eq!(e, TypeError::UnknownTrait("ImplicitlyDeletable".into()));
    let e = err("def consume[T: Movable & ImplicitlyDeletable](var value: T):\n    pass\n");
    assert_eq!(e, TypeError::UnknownTrait("ImplicitlyDeletable".into()));
}

#[test]
fn rejects_bounded_type_parameter_forwarded_to_stronger_bound() {
    // `T: AnyType` cannot be passed where `Quackable` is required.
    let e = err_std(
        "trait Quackable:\n    def quack(self) -> String:\n        ...\n\ndef needs[U: Quackable](x: U) -> String:\n    return x.quack()\n\ndef weak[T: AnyType](x: T) -> String:\n    return needs(x)\n",
    );
    assert!(
        matches!(e, TypeError::TraitNotSatisfied { .. }),
        "got {e:?}"
    );
}

#[test]
fn accepts_forwarding_a_bounded_type_parameter() {
    // `T: Quackable` may be forwarded to a `[U: Quackable]` parameter.
    ok_std(
        "trait Quackable:\n    def quack(self) -> String:\n        ...\n\ndef needs[U: Quackable](x: U) -> String:\n    return x.quack()\n\ndef fwd[T: Quackable](x: T) -> String:\n    return needs(x)\n",
    );
}

#[test]
fn rejects_duplicate_trait_declaration() {
    let e = err(
        "trait Q:\n    def m(self) -> Int:\n        ...\n\ntrait Q:\n    def n(self) -> Int:\n        ...\n",
    );
    assert_eq!(e, TypeError::Redeclaration("Q".into()));
}

// --- Value parameters + comptime (Phase 2) ---

const FIXEDBUF: &str = "@fieldwise_init\nstruct FixedBuffer[size: Int]:\n    var tag: Int\n\n    def capacity(self) -> Int:\n        return Self.size\n";

#[test]
fn accepts_value_parameter_struct_and_self_read() {
    ok(&format!(
        "{FIXEDBUF}var b: FixedBuffer[8] = FixedBuffer[8](0)\nvar c: Int = b.capacity()\n"
    ));
}

#[test]
fn self_value_parameter_reads_at_its_declared_type() {
    const TAGGED: &str =
        "struct Tagged[s: String, f: Float64]:\n    def __init__(out self):\n        pass\n\n";
    ok_std(&format!(
        "{TAGGED}    def name(self) -> String:\n        return Self.s\n\n    @staticmethod\n    def scale() -> Float64:\n        return Self.f * 2\n"
    ));
    let e = err_std(&format!(
        "{TAGGED}    def name(self) -> Int:\n        return Self.s\n"
    ));
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn accepts_comptime_arithmetic_argument() {
    ok(&format!(
        "{FIXEDBUF}var b: FixedBuffer[2 + 3 * 2] = FixedBuffer[8](0)\n"
    ));
}

#[test]
fn accepts_value_parameter_function() {
    ok_std("def doubled[n: Int]() -> Int:\n    return n * 2\n\nvar d: Int = doubled[21]()\n");
}

#[test]
fn accepts_comptime_constant_as_value_argument() {
    ok(&format!(
        "comptime N = 4 + 4\n{FIXEDBUF}var b: FixedBuffer[N] = FixedBuffer[N](0)\nvar n: Int = N\n"
    ));
}

#[test]
fn accepts_explicit_type_argument() {
    ok(
        "@fieldwise_init\nstruct Box[T: Copyable & Movable & Deinitable]:\n    var v: Self.T\n\nvar b: Box[Int] = Box[Int](5)\n",
    );
}

#[test]
fn distinct_value_arguments_are_distinct_types() {
    // `FixedBuffer[5]` and `FixedBuffer[6]` are different types.
    let e = err(&format!(
        "{FIXEDBUF}var b: FixedBuffer[5] = FixedBuffer[6](0)\n"
    ));
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn rejects_uninferable_value_parameter() {
    // A value parameter cannot be inferred; it must be supplied explicitly.
    let e = err(&format!(
        "{FIXEDBUF}var b: FixedBuffer[4] = FixedBuffer(0)\n"
    ));
    assert!(
        matches!(&e, TypeError::CannotInferTypeParam { param, .. } if param == "size"),
        "got {e:?}"
    );
}

#[test]
fn accepts_float_value_parameter_type() {
    ok("@fieldwise_init\nstruct Measurement[value: Float64]:\n    var tag: Int\n");
}

#[test]
fn rejects_non_comptime_value_argument() {
    // A runtime variable is not a compile-time constant.
    let e = err(&format!(
        "{FIXEDBUF}var x: Int = 3\nvar b: FixedBuffer[x] = FixedBuffer[x](0)\n"
    ));
    assert!(matches!(e, TypeError::DynamicParameterValue), "got {e:?}");
}

#[test]
fn rejects_type_argument_for_value_parameter() {
    let e = err(&format!(
        "{FIXEDBUF}var b: FixedBuffer[Int] = FixedBuffer[Int](0)\n"
    ));
    assert!(
        matches!(&e, TypeError::ParamValueType { param, .. } if param == "size"),
        "got {e:?}"
    );
}

#[test]
fn overloaded_generic_parameter_error_names_its_declaration() {
    // An overload's binders are owned by its declaration, so a mismatched
    // parameter names the function as the pin does, not its owner.
    let e = err_std(
        "def g[Tr: type_of(AnyType) = 3](x: Int) -> Int:\n    return x\n\n\
         def g[Tr: type_of(AnyType) = Copyable](x: String) -> Int:\n    return 0\n\n\
         def main():\n    print(g(1))\n",
    );
    assert!(
        matches!(&e, TypeError::ParamValueType { callee, param, .. }
            if callee.as_deref() == Some("g") && param == "Tr"),
        "got {e:?}"
    );
}

#[test]
fn rejects_wrong_parameter_count() {
    let e = err(&format!(
        "{FIXEDBUF}var b: FixedBuffer[8, 9] = FixedBuffer[8, 9](0)\n"
    ));
    assert!(
        matches!(e, TypeError::WrongTypeArgCount { .. }),
        "got {e:?}"
    );
}

#[test]
fn rejects_non_comptime_constant_definition() {
    // A `comptime NAME = <runtime value>` is the check's to reject: it binds
    // every compile-time declaration, which the elaborator keeps as written.
    err("def main():\n    var x: Int = 1\n    comptime N = x\n    print(N)\n");
}

#[test]
fn rejects_explicit_params_on_non_generic_function() {
    let e = err("def f(x: Int) -> Int:\n    return x\n\nvar y: Int = f[Int](1)\n");
    assert!(
        matches!(e, TypeError::WrongTypeArgCount { expected: 0, .. }),
        "got {e:?}"
    );
}

#[test]
fn explicit_initializer_parameters_bind_beside_the_struct_bracket() {
    // `S[2].__init__[5]()`: the type's bracket binds `n`, the list after
    // `.__init__` binds the initializer's own `k`, as at the pin.
    ok_std(
        "struct S[n: Int]:\n    var a: Int\n    def __init__[k: Int](out self):\n        self.a = k + Self.n\n\ndef main():\n    print(S[2].__init__[5]().a)\n",
    );
}

#[test]
fn construction_bracket_on_a_struct_without_parameters_is_rejected() {
    // A construction's bracket is the type's: the pin's "unexpected
    // parameter", even where the initializer has a parameter of its own.
    let e = err_std(
        "struct Q:\n    var a: Int\n    def __init__[k: Int](out self):\n        self.a = k\n\ndef main():\n    print(Q[7]().a)\n",
    );
    assert!(
        matches!(
            e,
            TypeError::WrongTypeArgCount {
                expected: 0,
                got: 1,
                ..
            }
        ),
        "got {e:?}"
    );
}

// --- SIMD ---

#[test]
fn accepts_simd_construction_ops_and_index() {
    ok_std(
        "var v: SIMD[DType.int32, 4] = SIMD[DType.int32, 4](1, 2, 3, 4)\nvar w: SIMD[DType.int32, 4] = v + v * v\nvar lane: Int32 = w[0]\n",
    );
}

#[test]
fn accepts_simd_splat_construction() {
    ok_std("var v: SIMD[DType.uint8, 8] = SIMD[DType.uint8, 8](7)\n");
}

#[test]
fn accepts_simd_comparison_mask() {
    ok_std(
        "var v: SIMD[DType.float32, 4] = SIMD[DType.float32, 4](1.0, 2.0, 3.0, 4.0)\nvar m: SIMD[DType.bool, 4] = v.lt(v)\n",
    );
}

#[test]
fn simd_comparison_types_the_reducing_dunder() {
    // `==` over vectors is `SIMD.__eq__`, a `Bool`, and an ordered
    // comparison's one-lane assertion is the reached instance's, so an
    // uncalled body may spell it.
    ok_std(
        "def never(v: SIMD[DType.int32, 4]) -> Bool:\n    return v < v\n\ndef main():\n    var v = SIMD[DType.int32, 4](1, 2, 3, 4)\n    var same: Bool = v == v\n    var chained: Bool = Int32(1) < Int32(2) < Int32(3) or False\n",
    );
}

#[test]
fn accepts_literal_splat_in_simd_operator() {
    ok_std(
        "var v: SIMD[DType.int32, 4] = SIMD[DType.int32, 4](1, 2, 3, 4)\nvar w: SIMD[DType.int32, 4] = v + 100\n",
    );
}

#[test]
fn accepts_scalar_alias_types_and_construction() {
    ok_std("var a: Int8 = Int8(5)\nvar b: UInt32 = UInt32(9)\nvar c: Float32 = Float32(1.5)\n");
}

#[test]
fn generic_alias_call_binds_its_brackets_as_the_type_position_does() {
    let prefix = "@fieldwise_init\nstruct Pt[T: AnyType](Copyable):\n    var x: Int\n\ncomptime P[T: AnyType] = Pt[T]\ncomptime N[k: Int] = k\ncomptime G[n: Int]: AnyType where (n > 0, \"positive only\") = Pt[Int]\n\n";
    ok_std(&format!(
        "{prefix}def main():\n    var p = P[Int](8)\n    var g = G[2](8)\n"
    ));
    let arity = err_std(&format!(
        "{prefix}def main():\n    var p = P[Int, Bool](8)\n"
    ));
    assert!(
        matches!(&arity, TypeError::WrongTypeArgCount { name, expected: 1, got: 2 } if name == "P"),
        "{arity:?}"
    );
    let violated = err_std(&format!("{prefix}def main():\n    var g = G[0](8)\n"));
    assert!(
        matches!(&violated, TypeError::BadCall { reason, .. } if reason.contains("positive only")),
        "{violated:?}"
    );
    let value = err_std(&format!("{prefix}def main():\n    var n = N[3]()\n"));
    assert!(
        matches!(&value, TypeError::UndefinedVariable(name) if name == "N"),
        "{value:?}"
    );
}

#[test]
fn byte_alias_contextually_materializes_with_integer_wrapping() {
    ok_std("var byte: Byte = 255\nvar same: UInt8 = byte\n");
    ok_std("var wrapped_zero: Byte = 256\nvar wrapped_max: Byte = -1\n");
}

#[test]
fn accepts_comptime_simd_width() {
    ok_std("comptime W = 2 * 2\nvar v: SIMD[DType.int32, W] = SIMD[DType.int32, W](1, 2, 3, 4)\n");
}

#[test]
fn layout_query_simd_widths_keep_application_identity() {
    let prefix = "from std.sys import size_of\n\nstruct Pair:\n    var a: Int\n    var b: Bool\n\ndef h[T: AnyType](x: SIMD[DType.float32, size_of[T]()]) -> Int:\n    return Int(x[0])\n\n";
    ok_std(&format!(
        "{prefix}def main():\n    var v = SIMD[DType.float32, size_of[Pair]()](3.0)\n    var result = h[Pair](v)\n"
    ));
    let mismatch = err_std(&format!(
        "{prefix}def main():\n    var result = h[Pair](SIMD[DType.float32, 16](3.0))\n"
    ));
    assert!(
        matches!(&mismatch, TypeError::TypeMismatch { expected, found, .. }
            if expected.contains("size_of") && expected.contains("[Pair]")
                && found == "SIMD[DType.float32, 16]"),
        "{mismatch:?}"
    );
    for shape in ["size_of[Int, Bool]()", "size_of[Int](1)", "size_of[3]()"] {
        let error = err_std(&format!(
            "from std.sys import size_of\n\ndef main():\n    print({shape})\n"
        ));
        assert!(
            matches!(&error, TypeError::BadCall { reason, .. }
                if reason == "no overload matches the supplied arguments"),
            "{shape}: {error:?}"
        );
    }
}

#[test]
fn called_function_in_a_signature_keeps_application_identity() {
    let prefix = "def h(n: Int) -> Int:\n    return n * 2\n\n\
        def make[n: Int]() -> SIMD[DType.int32, h(n)]:\n    return SIMD[DType.int32, h(n)](7)\n\n\
        def total[n: Int](v: SIMD[DType.int32, h(n)]) -> Int:\n    return n\n\n\
        struct Wrap[n: Int]:\n    var v: SIMD[DType.int32, later(Self.n)]\n\n\
        \x20   def __init__(out self):\n        self.v = 3\n\n\
        def later(n: Int) -> Int:\n    return n * 2\n\n";
    ok_std(&format!(
        "{prefix}def main():\n    var v: SIMD[DType.int32, h(2)] = make[2]()\n    \
         var explicit = total[2](v)\n    var inferred = total(v)\n    \
         var w = Wrap[2]()\n    var field: SIMD[DType.int32, later(2)] = w.v\n"
    ));
    let computed = err_std(&format!(
        "{prefix}def main():\n    var v: SIMD[DType.int32, 4] = make[2]()\n"
    ));
    assert!(
        matches!(computed, TypeError::TypeMismatch { expected, found, .. }
            if expected == "SIMD[DType.int32, 4]" && found == "SIMD[DType.int32, h(2)]")
    );
    let argument = err_std(&format!(
        "{prefix}def main():\n    var result = total[2](SIMD[DType.int32, 4](3))\n"
    ));
    assert!(
        matches!(argument, TypeError::TypeMismatch { expected, found, .. }
            if expected == "SIMD[DType.int32, h(2)]" && found == "SIMD[DType.int32, 4]")
    );
    // A width the function does not spell leaves the parameter unsolved.
    assert!(
        check_with_std(&format!(
            "{prefix}def main():\n    var result = total(SIMD[DType.int32, 4](3))\n"
        ))
        .is_err()
    );
}

#[test]
fn called_callable_shapes_keep_application_identity() {
    let prefix = "def twice[k: Int]() -> Int:\n    return k * 2\n\n\
        def ov(n: Int) -> Int:\n    return n * 2\n\n\
        def ov(b: Bool) -> Int:\n    return 8\n\n\
        def d(n: Int, m: Int = 3) -> Int:\n    return n + m\n\n\
        struct S:\n    @staticmethod\n    def f(n: Int) -> Int:\n        return n * 2\n\n\
        struct G[k: Int]:\n    var v: SIMD[DType.int32, Self.w()]\n\n\
        \x20   def __init__(out self):\n        self.v = 3\n\n\
        \x20   @staticmethod\n    def w() -> Int:\n        return Self.k * 2\n\n\
        def generic[n: Int]() -> SIMD[DType.int32, twice[n]()]:\n    \
        return SIMD[DType.int32, twice[n]()](7)\n\n\
        def overloaded[n: Int]() -> SIMD[DType.int32, ov(n)]:\n    \
        return SIMD[DType.int32, ov(n)](7)\n\n\
        def defaulted[n: Int]() -> SIMD[DType.int32, d(n)]:\n    \
        return SIMD[DType.int32, d(n, m=3)](7)\n\n\
        def static[n: Int]() -> SIMD[DType.int32, S.f(n)]:\n    \
        return SIMD[DType.int32, S.f(n)](7)\n\n\
        def on_instance[n: Int](v: SIMD[DType.int32, G[n].w()]) -> Int:\n    return n\n\n";
    ok_std(&format!(
        "{prefix}def main():\n    var a: SIMD[DType.int32, twice[2]()] = generic[2]()\n    \
         var b: SIMD[DType.int32, ov(2)] = overloaded[2]()\n    \
         var c: SIMD[DType.int32, d(2, 3)] = defaulted[2]()\n    \
         var e: SIMD[DType.int32, S.f(2)] = static[2]()\n    \
         var g = G[2]()\n    var field: SIMD[DType.int32, G[2].w()] = g.v\n    \
         var explicit = on_instance[2](g.v)\n    var inferred = on_instance(g.v)\n"
    ));
    // An application is not the value it computes, and one overload is not
    // another.
    let computed = err_std(&format!(
        "{prefix}def main():\n    var a: SIMD[DType.int32, 4] = generic[2]()\n"
    ));
    assert!(matches!(computed, TypeError::TypeMismatch { expected, .. }
            if expected == "SIMD[DType.int32, 4]"));
    assert!(
        check_with_std(&format!(
            "{prefix}def main():\n    var b: SIMD[DType.int32, ov(True)] = overloaded[2]()\n"
        ))
        .is_err()
    );
}

#[test]
fn called_generic_callable_binds_its_parameters_as_a_call_does() {
    let prefix = "def idt[T: ImplicitlyCopyable](x: T) -> T:\n    return x\n\n\
        def d[n: Int = 2]() -> Int:\n    return n\n\n\
        def many[*Ts: AnyType](n: Int) -> Int:\n    return n\n\n\
        def generic[n: Int]() -> SIMD[DType.int32, idt(n)]:\n    \
        return SIMD[DType.int32, idt(n)](7)\n\n\
        def defaulted[n: Int]() -> SIMD[DType.int32, d()]:\n    \
        return SIMD[DType.int32, d()](n)\n\n";
    ok_std(&format!(
        "{prefix}def main():\n    var a: SIMD[DType.int32, idt(2)] = generic[2]()\n    \
         var b: SIMD[DType.int32, d[2]()] = defaulted[3]()\n"
    ));
    // The type parameter is bound by the argument, and the application is
    // not the value it computes.
    let computed = check_with_std(&format!(
        "{prefix}def main():\n    var a: SIMD[DType.int32, 2] = generic[2]()\n"
    ))
    .expect_err("an application is not its value");
    assert!(matches!(computed, TypeError::TypeMismatch { found, .. }
            if found == "SIMD[DType.int32, idt[Int](2)]"));
    // A callable over a pack is applied as any other, and its application
    // is not its value either.
    let packed = "def packed[n: Int]() -> SIMD[DType.int32, many(n)]:\n    \
        return SIMD[DType.int32, many(n)](7)\n\n";
    ok_std(&format!(
        "{prefix}{packed}def main():\n    var p = packed[2]()\n"
    ));
    let unfolded = check_with_std(&format!(
        "{prefix}{packed}def main():\n    var p: SIMD[DType.int32, 2] = packed[2]()\n"
    ))
    .expect_err("an application over a pack is not its value");
    assert!(matches!(unfolded, TypeError::TypeMismatch { .. }));
}

#[test]
fn comptime_not_and_conditional_compile_to_parameter_operators() {
    let prefix = "def h(n: Int) -> Int:\n    return n * 2\n\n\
        struct Flag[b: Bool]:\n    var x: Int\n\n\
        \x20   def __init__(out self):\n        self.x = 0\n\n\
        def negated[n: Int]() -> Flag[not (n == 9)]:\n    return Flag[n != 9]()\n\n\
        def chosen[n: Int]() -> SIMD[DType.int32, n if n > 2 else h(n)]:\n    \
        return SIMD[DType.int32, n if n > 2 else h(n)](7)\n\n";
    ok_std(&format!(
        "{prefix}def main():\n    var t: Flag[True] = negated[1]()\n    \
         var f: Flag[not (9 == 9)] = negated[9]()\n    \
         var taken: SIMD[DType.int32, 4] = chosen[4]()\n    \
         var other: SIMD[DType.int32, h(1)] = chosen[1]()\n"
    ));
    // The untaken arm's application stays an application.
    assert!(
        check_with_std(&format!(
            "{prefix}def main():\n    var other: SIMD[DType.int32, 2] = chosen[1]()\n"
        ))
        .is_err()
    );
    // The negation of a comparison is not the comparison that decides the
    // same.
    let respelled = err_std(
        "struct Flag[b: Bool]:\n    var x: Int\n\n\
         \x20   def __init__(out self):\n        self.x = 0\n\n\
         def negated[n: Int]() -> Flag[not (n > 9)]:\n    return Flag[n <= 9]()\n",
    );
    assert!(matches!(respelled, TypeError::TypeMismatch { .. }));
}

#[test]
fn rejects_a_raising_call_in_a_type_parameter() {
    let raising = err_std(
        "def r(n: Int) raises -> Int:\n    return n * 2\n\n\
         def gen[n: Int]() -> SIMD[DType.int32, r(n)]:\n    return SIMD[DType.int32, 2](7)\n",
    );
    assert!(
        matches!(&raising, TypeError::BadCall { func, reason }
            if func == "r" && reason == "cannot call raising function in type parameter"),
        "got {raising:?}"
    );
}

#[test]
fn rejects_non_positive_width() {
    let e = err("def f(x: SIMD[DType.int32, 0]) -> Int:\n    return 1\n");
    assert!(matches!(e, TypeError::BadSimdWidth(_)), "got {e:?}");
}

#[test]
fn accepts_non_power_of_two_width() {
    ok("def f(x: SIMD[DType.int32, 3]) -> Int:\n    return 1\n");
}

#[test]
fn rejects_unknown_dtype() {
    let e = err("var v: SIMD[DType.foo, 4] = SIMD[DType.foo, 4](1)\n");
    assert!(matches!(e, TypeError::BadDtype(_)), "got {e:?}");
}

#[test]
fn rejects_mixed_dtype_operands() {
    let e = err_std(
        "var a: SIMD[DType.int32, 4] = SIMD[DType.int32, 4](1, 2, 3, 4)\nvar b: SIMD[DType.int64, 4] = SIMD[DType.int64, 4](1, 2, 3, 4)\nvar c: SIMD[DType.int32, 4] = a + b\n",
    );
    assert!(matches!(e, TypeError::BadOperator { .. }), "got {e:?}");
}

#[test]
fn integer_simd_division_is_the_declared_dunder() {
    ok_std(
        "def main():\n    var a = SIMD[DType.int32, 4](1, 2, 3, 4)\n    var b: SIMD[DType.int32, 4] = a / a\n    b /= a\n",
    );
}

#[test]
fn rejects_indexing_a_non_simd() {
    let e = err("var x: Bool = True\nvar y: Bool = x[0]\n");
    assert!(matches!(e, TypeError::NotIndexable(_)), "got {e:?}");
}

#[test]
fn accepts_lanes_and_simd_methods_on_host_scalars() {
    ok_std(
        "def main():\n    var x = Int(5)\n    var lane: Int = x[0]\n    x[0] = 7\n    var f: Float64 = Float64(1.5)[0]\n    var m: SIMD[DType.bool, 1] = Float64(1.5).ne(2.5)\n    var total: UInt = UInt(4).reduce_add()\n    var narrow: Int32 = x.cast[DType.int32]()\n",
    );
}

#[test]
fn accepts_simd_negation_select_and_reductions() {
    check_with_std(
        "def main():\n    var v = SIMD[DType.int32, 4](1, 2, 3, 4)\n    var n: SIMD[DType.int32, 4] = -v\n    var total: Int32 = v.reduce_add()\n    var m = v.lt(SIMD[DType.int32, 4](3, 3, 3, 3))\n    var blended: SIMD[DType.int32, 4] = m.select(v, -v)\n    var splatted: SIMD[DType.int32, 4] = m.select(v, 0)\n    var all_set: Bool = m.reduce_and()\n    var any_set: Bool = m.reduce_or()\n    var i: Int = SIMD[DType.int, 2](1, 2).reduce_add()\n",
    )
    .expect("expected the program to type-check");
}

#[test]
fn accepts_simd_dtype_cast() {
    // `cast` is `SIMD`'s declared member, bool casts included.
    check_with_std(
        "def main():\n    var v = SIMD[DType.int32, 4](1, -2, 3, -300)\n    var u: SIMD[DType.uint8, 4] = v.cast[DType.uint8]()\n    var f: SIMD[DType.float32, 4] = v.cast[DType.float32]()\n    var back: SIMD[DType.int32, 4] = f.cast[DType.int32]()\n    var scalar: Int8 = Byte(200).cast[DType.int8]()\n    var m: SIMD[DType.bool, 4] = v.cast[DType.bool]()\n    var n: SIMD[DType.int8, 4] = m.cast[DType.int8]()\n",
    )
    .expect("expected the program to type-check");
}

#[test]
fn accepts_simd_shuffle_masks() {
    check_with_std(
        "def main():\n    var v = SIMD[DType.int32, 4](10, 20, 30, 40)\n    var r: SIMD[DType.int32, 4] = v.shuffle[3, 2, 1, 0]()\n    var pair: SIMD[DType.int32, 2] = v.slice[2, offset=1]()\n    var one: Int32 = v.slice[1, offset=3]()\n    var wide: SIMD[DType.int32, 8] = v.join(v)\n    var lanes: SIMD[DType.int32, 4] = v.insert[offset=2](pair)\n    var mixed: SIMD[DType.int32, 8] = v.interleave(v)\n",
    )
    .expect("expected the program to type-check");
}

#[test]
fn rejects_bad_simd_slices_and_lane_method_calls() {
    // `SIMD`'s initializers are the bundled library's.
    let err = |source: &str| check_with_std(source).expect_err("expected a type error");
    // The declared `join` takes a vector of the receiver's own type. A
    // slice's bounds are `slice`'s instance constraint
    // (`assets/type_error/lane_gather_template_slice_bounds.mojo`), and a
    // shuffle mask's count and range are `_shuffle_list`'s
    // constraints (`assets/type_error/simd_shuffle_width_mismatch.mojo`,
    // `assets/type_error/simd_shuffle_index_out_of_range.mojo`).
    assert!(err(
        "def main():\n    var v = SIMD[DType.int32, 4](1, 2, 3, 4)\n    var bad = v.join(SIMD[DType.int32, 2](1, 2))\n"
    )
    .to_string()
    .contains("invalid call to 'join'"));
    // Lane indices are compile-time values: no `shuffle` overload binds a
    // run-time one.
    assert!(err(
        "def main():\n    var v = SIMD[DType.int32, 2](1, 2)\n    var i = 1\n    var bad = v.shuffle[i]()\n"
    )
    .to_string()
    .contains("invalid call to 'shuffle'"));
}

#[test]
fn rejects_simd_mask_negation_and_shape_misuse() {
    // A bool mask does not negate: `SIMD.__neg__`'s `comptime assert` fails
    // in the instance (`assets/type_error/simd_bool_mask_negate.mojo`).
    // The cases of the declared `select` must share the mask's width (a
    // non-`bool` mask fails its `comptime assert` in the instance:
    // `assets/type_error/simd_select_non_bool_mask.mojo`).
    assert!(
        check_with_std(
            "def main():\n    var m = SIMD[DType.int32, 2](1, 2).lt(SIMD[DType.int32, 2](2, 2))\n    var bad = m.select(SIMD[DType.int32, 4](1, 2, 3, 4), 0)\n"
        )
        .is_err()
    );
    // The bitwise reductions take integer or bool lanes; a float one fails
    // the declared `reduce_and`'s `comptime assert` in the instance
    // (`assets/type_error/simd_float_reduce_and.mojo`).
    ok_std(
        "def main():\n    var v = SIMD[DType.int32, 2](1, 2)\n    var bits: Int32 = v.reduce_and()\n",
    );
}

#[test]
fn accepts_runtime_scalar_dtype_conversions() {
    // Explicit construction converts: runtime integers wrap to any integer
    // width and convert to float lanes; floats adjust precision.
    ok_std(
        "def main():\n    var i = 300\n    var b: Byte = Byte(i)\n    var u: UInt32 = UInt32(UInt(70000))\n    var w: Int32 = Int32(b)\n    var f: Float32 = Float32(2.75)\n    var g: Float32 = Float32(i)\n    var v: SIMD[DType.uint8, 4] = SIMD[DType.uint8, 4](Byte(i), 1, 2, 3)\n",
    );
}

#[test]
fn accepts_intable_sources_for_integer_lanes() {
    // Integer-Scalar construction accepts any Intable value: a bounded
    // parameter or a conforming struct, converted through `__int__`.
    ok_std(
        "@fieldwise_init\nstruct W(Intable):\n    var n: Int\n\n    def __int__(self) -> Int:\n        return self.n\n\ndef to_byte[T: Intable](x: T) -> Byte:\n    return Byte(x)\n\ndef main():\n    var b = to_byte(W(261))\n    var c = Byte(W(300))\n",
    );
}

#[test]
fn float_sources_for_integer_lanes_type_check() {
    // A float literal selects the `FloatLiteral` initializer, whose
    // float-dtype assert fails at elaboration, as at the pin; a float value
    // converts through `SIMD`'s cast initializer (`Int8(f)` truncates).
    ok_std("def main():\n    var b = Byte(1.5)\n");
    ok_std("def main():\n    var f = 2.5\n    var b = Int8(f)\n");
    ok_std("def main():\n    var g: Float32 = Float32(1.0)\n    var b = Int8(g)\n");
}

#[test]
fn accepts_float_literal_element_for_integer_dtype() {
    // Each element converts through the declared `@implicit
    // SIMD.__init__(FloatLiteral)`, whose instance asserts a float dtype.
    ok_std("var v: SIMD[DType.int32, 2] = SIMD[DType.int32, 2](1.5, 2.5)\n");
}

#[test]
fn distinct_simd_widths_are_distinct_types() {
    let e = err_std("var v: SIMD[DType.int32, 4] = SIMD[DType.int32, 2](1, 2)\n");
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

// --- Path-sensitive return checking ---

#[test]
fn accepts_return_on_all_if_paths() {
    // Every arm (including else) returns.
    ok_std(
        "def sign(n: Int) -> Int:\n    if n > 0:\n        return 1\n    elif n < 0:\n        return -1\n    else:\n        return 0\n",
    );
}

#[test]
fn accepts_trailing_return_after_a_loop() {
    ok_std("def f(n: Int) -> Int:\n    for i in range(n):\n        return i\n    return -1\n");
}

#[test]
fn accepts_no_return_when_return_type_is_none() {
    // A function without a declared return type may fall off the end (yields None).
    ok("def noop(x: Int):\n    pass\n");
}

#[test]
fn rejects_falling_off_the_end() {
    let e = err("def f() -> Int:\n    var x: Int = 1\n");
    assert_eq!(e, TypeError::MissingReturn("f".into()));
}

#[test]
fn rejects_if_without_else() {
    // No `else`, so a path falls through without returning.
    let e = err_std("def f(n: Int) -> Int:\n    if n > 0:\n        return 1\n");
    assert_eq!(e, TypeError::MissingReturn("f".into()));
}

#[test]
fn rejects_return_only_inside_a_loop() {
    // Conservative: a loop may run zero times, so it doesn't guarantee a return.
    let e = err("def f(n: Int) -> Int:\n    for i in range(n):\n        return i\n");
    assert_eq!(e, TypeError::MissingReturn("f".into()));
}

#[test]
fn while_true_without_its_own_break_ends_a_return_path() {
    // `while True:` leaves only through a `break` of its own, as upstream's
    // `Bool._unsafe_get_enum_payload` relies on; an inner loop's `break`
    // stays inside it.
    ok("def f() -> Int:\n    while True:\n        pass\n");
    ok("def f(n: Int) -> Int:\n    while True:\n        if n > 0:\n            return n\n");
    ok("def f(n: Int) -> Int:\n    while True:\n        while n > 0:\n            break\n");
    for body in [
        "    while True:\n        break\n",
        "    while True:\n        if n > 0:\n            break\n",
        "    while n > 0:\n        pass\n",
    ] {
        let e = err_std(&format!("def f(n: Int) -> Int:\n{body}"));
        assert_eq!(e, TypeError::MissingReturn("f".into()));
    }
}

#[test]
fn a_failing_comptime_assert_ends_a_return_path() {
    // A `comptime assert` whose condition folds to `False` ends every path
    // through it, as the pin's constraint failure does; one over a
    // parameter does not.
    for condition in ["False", "not True", "NO"] {
        ok_std(&format!(
            "comptime NO = False\n\ndef k[n: Int]() -> Int:\n    comptime if n == 1:\n        return 1\n    else:\n        comptime assert {condition}, \"no\"\n"
        ));
    }
    ok_std(
        "def k[n: Int](out r: Int):\n    comptime if n == 1:\n        r = 1\n    else:\n        comptime assert False\n",
    );
    ok_std(
        "struct S[n: Int]:\n    var x: Int\n    def __init__(out self):\n        comptime if Self.n == 1:\n            self.x = 1\n        else:\n            comptime assert False\n",
    );
    for condition in ["n == 2", "n == 2 and False"] {
        let e = err_std(&format!(
            "def k[n: Int]() -> Int:\n    comptime if n == 1:\n        return 1\n    else:\n        comptime assert {condition}, \"no\"\n"
        ));
        assert_eq!(e, TypeError::MissingReturn("k".into()));
    }
}

#[test]
fn rejects_method_missing_return() {
    let e = err(
        "@fieldwise_init\nstruct P:\n    var x: Int\n\n    def get(self) -> Int:\n        pass\n",
    );
    assert_eq!(e, TypeError::MissingReturn("get".into()));
}

// --- Exceptions ---

#[test]
fn accepts_raise_and_try_except() {
    ok_std("try:\n    raise Error(\"boom\")\nexcept e:\n    var x: Int = 1\n");
}

#[test]
fn accepts_string_shorthand_raise() {
    ok_std("def boom() raises:\n    raise \"oops\"\n");
}

#[test]
fn accepts_try_else_finally_and_bound_error() {
    // `except e:` binds `e: Error`, usable (e.g. re-raised).
    ok_std(
        "def reraiser() raises:\n    try:\n        raise \"x\"\n    except e:\n        raise e^\n    else:\n        pass\n    finally:\n        pass\n",
    );
}

#[test]
fn enforces_raises_effect_at_call_sites() {
    let source = "def boom() raises -> Int:\n    raise \"deep\"\n    return 0\n\ndef caller() -> Int:\n    return boom()\n";
    assert!(matches!(err_std(source), TypeError::UnhandledRaise(_)));
    ok_std(
        "def boom() raises -> Int:\n    raise \"deep\"\n    return 0\n\ndef caller() raises -> Int:\n    return boom()\n",
    );
}

#[test]
fn enforces_raises_effect_at_struct_operators() {
    // A raising dunder makes its operator a raising call, plain or reflected.
    let declarations = "@fieldwise_init\nstruct M(ImplicitlyCopyable):\n    var v: Int\n    def __add__(self, o: M) raises -> M:\n        return self\n    def __radd__(self, o: Int) raises -> M:\n        return self\n";
    for body in ["return m + m", "return 1 + m"] {
        assert!(matches!(
            err(&format!(
                "{declarations}\ndef caller(m: M) -> M:\n    {body}\n"
            )),
            TypeError::UnhandledRaise(_)
        ));
        ok(&format!(
            "{declarations}\ndef caller(m: M) raises -> M:\n    {body}\n"
        ));
    }
}

#[test]
fn binds_a_function_named_bare_as_a_compile_time_value() {
    // A module, local, or struct `comptime` naming a function binds its
    // symbol at its signature, which a call of the binding calls and
    // `OptionalReg`'s `@implicit` initializer converts.
    ok_std(
        "from std.collections import OptionalReg\n\
        def sq(x: Int) -> Int:\n    return x * x\n\n\
        comptime h: def(Int) thin -> Int = sq\n\
        comptime g: OptionalReg[def(Int) thin -> Int] = sq\n\
        struct D:\n    comptime f = OptionalReg[def(Int) thin -> Int](sq)\n\n\
        def main():\n    comptime u = sq\n    var a: Int = h(2) + u(3)\n\
        \x20   comptime if g:\n        _ = D.f\n",
    );
    // An overload set named bare selects no declaration.
    let overloaded = err_std(
        "def f(x: Int) -> Int:\n    return x\n\n\
        def f(x: String) -> Int:\n    return 1\n\n\
        comptime h = f\n",
    );
    assert!(
        matches!(&overloaded, TypeError::OverloadedReference(name) if name == "f"),
        "got {overloaded:?}"
    );
}

#[test]
fn binds_a_function_specialization_as_a_compile_time_value() {
    // A bracket over a function binds its specialization's symbol at the
    // instance's signature, which a call of the binding calls; an
    // annotation selects one declaration of an overload set.
    ok_std(
        "def twice[n: Int]() -> Int:\n    return 2 * n\n\n\
        def f(x: Int) -> Int:\n    return x\n\n\
        def f(x: String) -> Int:\n    return 1\n\n\
        comptime g = twice[4]\n\
        comptime k: def(Int) thin -> Int = f\n\
        def main():\n    comptime h = twice[5]\n    var a: Int = g() + h() + k(1)\n",
    );
    // The specialization's signature must convert to the annotation.
    let mismatch = err_std(
        "def twice[n: Int]() -> Int:\n    return 2 * n\n\n\
        comptime k: def(String) thin -> Int = twice[4]\n",
    );
    assert!(
        matches!(&mismatch, TypeError::TypeMismatch { context, .. } if context == "comptime initializer"),
        "got {mismatch:?}"
    );
}

#[test]
fn reads_a_static_method_through_its_struct_as_a_function_value() {
    ok_std(
        "struct S:\n    @staticmethod\n    def st(x: Int) -> Int:\n        return x + 1\n\n\
        def main():\n    var f = S.st\n    var g: Int = f(3)\n",
    );
    // A parametric struct's static is read at the instance it is spelled
    // through; a bare struct name binds none of its parameters, which the
    // pin rejects as a parametric runtime closure.
    let parametric = "struct P[T: AnyType]:\n    @staticmethod\n    def st(x: Int) -> Int:\n        \
        return x + 1\n\n";
    ok_std(&format!(
        "{parametric}def main():\n    var f = P[Int].st\n    var g: Int = f(3)\n"
    ));
    let unbound = err_std(&format!("{parametric}def main():\n    var f = P.st\n"));
    assert!(
        matches!(&unbound, TypeError::ParametricRuntimeClosure { unbound: Some((parameter, _)) } if parameter == "T"),
        "got {unbound:?}"
    );
}

#[test]
fn reads_an_instance_method_through_its_type_as_a_function_taking_the_receiver() {
    let declarations = "struct S:\n    var x: Int\n    def __init__(out self, x: Int):\n        \
        self.x = x\n    def get(self) -> Int:\n        return self.x\n    \
        def bump(mut self, d: Int):\n        self.x += d\n    \
        def r(ref self) -> ref[self.x] Int:\n        return self.x\n\n";
    ok_std(&format!(
        "{declarations}def main():\n    var s = S(1)\n    var f = S.get\n    \
        var g: Int = f(s)\n    var b: def(mut S, Int) thin -> None = S.bump\n    b(s, 2)\n"
    ));
    let wrong_receiver = err_std(&format!(
        "{declarations}def main():\n    var f = S.get\n    var g: Int = f(3)\n"
    ));
    assert!(
        matches!(&wrong_receiver, TypeError::TypeMismatch { .. }),
        "got {wrong_receiver:?}"
    );
    // A `ref self` method is generic over its receiver's mutability, which
    // the read binds none of.
    let ref_receiver = err_std(&format!("{declarations}def main():\n    var f = S.r\n"));
    assert!(
        matches!(&ref_receiver, TypeError::ParametricRuntimeClosure { unbound: Some((parameter, _)) } if parameter == "self_is_mut"),
        "got {ref_receiver:?}"
    );
}

#[test]
fn types_a_ref_arguments_implicit_mutability_as_raw_storage() {
    // Upstream's implicit `x_is_mut` is a raw `!kgen.scalar<bool>`, which
    // the unbound-binder rejection names.
    let unbound = err_std("def r(ref x: Int):\n    print(x)\n\ndef main():\n    var f = r\n");
    assert!(
        unbound
            .to_string()
            .contains("parameter 'x_is_mut' of type '__mlir_type.`!kgen.scalar<bool>`'"),
        "got {unbound}"
    );
    // The same pair spelled in source is refused: only the implicit binder
    // is read as a raw mutability.
    let spelled = err_std(
        "def r[m: __mlir_type.`!kgen.scalar<bool>`, o: __mlir_type[`!lit.origin<`, m, `>`], \
         //](ref[o] x: Int):\n    print(x)\n\ndef main():\n    var y = 1\n    r(y)\n",
    );
    assert!(
        matches!(&spelled, TypeError::Unsupported(message) if message.contains("raw `!kgen.scalar<bool>`")),
        "got {spelled:?}"
    );
}

#[test]
fn enforces_raises_effect_at_instance_and_static_method_calls() {
    let declarations = "@fieldwise_init\nstruct Bomb:\n    var code: Int\n    def explode(self) raises -> Int:\n        raise \"boom\"\n    @staticmethod\n    def static_explode() raises -> Int:\n        raise \"boom\"\n";
    assert!(matches!(
        err_std(&format!(
            "{declarations}\ndef caller(b: Bomb) -> Int:\n    return b.explode()\n"
        )),
        TypeError::UnhandledRaise(_)
    ));
    assert!(matches!(
        err_std(&format!(
            "{declarations}\ndef caller() -> Int:\n    return Bomb.static_explode()\n"
        )),
        TypeError::UnhandledRaise(_)
    ));
    ok_std(&format!(
        "{declarations}\ndef caller(b: Bomb) raises -> Int:\n    return b.explode()\n"
    ));
}

#[test]
fn enforces_effects_after_free_overload_and_callable_selection() {
    let overloads = "def select(value: Int) -> Int:\n    return value\n\ndef select(value: StringLiteral) raises -> Int:\n    raise value\n    return 0\n";
    ok_std(&format!(
        "{overloads}\ndef safe() -> Int:\n    return select(7)\n"
    ));
    assert!(matches!(
        err_std(&format!(
            "{overloads}\ndef unsafe() -> Int:\n    return select(\"boom\")\n"
        )),
        TypeError::UnhandledRaise(_)
    ));

    let callable = "def boom() raises -> Int:\n    raise \"boom\"\n    return 0\n\ndef invoke(callback: def() raises thin -> Int) raises -> Int:\n    return callback()\n";
    ok_std(callable);
    assert!(matches!(
        err_std(
            "def boom() raises -> Int:\n    raise \"boom\"\n    return 0\n\ndef invoke(callback: def() thin -> Int) -> Int:\n    return callback()\n\ndef main():\n    print(invoke(boom))\n"
        ),
        TypeError::TypeMismatch { .. }
    ));
}

#[test]
fn accepts_error_typed_variable() {
    ok_std("var e: Error = Error(\"msg\")\n");
}

#[test]
fn accepts_transfer_sigil_as_identity() {
    ok("var x: Int = 1\nvar y: Int = x^\n");
}

#[test]
fn accepts_typed_errors_and_infers_the_except_binding() {
    ok_std(
        "@fieldwise_init\nstruct ValidationError:\n    var field: String\n    var reason: String\n\ndef validate(name: StringLiteral) raises ValidationError -> Int:\n    if name == \"\":\n        raise ValidationError(\"name\", \"empty\")\n    return 1\n\ndef main():\n    try:\n        var ignored = validate(\"\")\n    except error:\n        var field: String = error.field\n",
    );
}

#[test]
fn rejects_an_error_that_differs_from_the_declared_type() {
    let e = err_std(
        "@fieldwise_init\nstruct ValidationError:\n    var reason: String\n\ndef bad() raises ValidationError:\n    raise Error(\"wrong family\")\n",
    );
    assert!(
        matches!(e, TypeError::RaiseTypeMismatch { .. }),
        "got {e:?}"
    );
}

#[test]
fn a_never_call_ends_its_path_and_raises_never_is_nonraising() {
    ok_std(
        "def stop() raises -> Never:\n    raise Error(\"stop\")\n\ndef choose() raises -> Int:\n    stop()\n\ndef safe() raises Never -> Int:\n    return 7\n\ndef caller() -> Int:\n    return safe()\n",
    );
}

#[test]
fn a_never_value_does_not_convert_to_a_value_type() {
    let e = err_std(
        "def stop() raises -> Never:\n    raise Error(\"stop\")\n\ndef choose() raises -> Int:\n    return stop()\n",
    );
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn infers_parametric_error_types_from_callable_arguments() {
    ok_std(
        "@fieldwise_init\nstruct ValidationError:\n    var reason: String\n\ndef run_action[E: AnyType](action: def() raises E thin -> Int) raises E -> Int:\n    return action()\n\ndef safe() -> Int:\n    return 7\n\ndef fail() raises ValidationError -> Int:\n    raise ValidationError(\"failed\")\n\ndef safe_caller() -> Int:\n    return run_action(safe)\n\ndef typed_caller() raises ValidationError -> Int:\n    return run_action(fail)\n",
    );
}

/// The struct, its initializer generic over the error its callable raises,
/// for the tests of an applied construction's raised type.
const FILL_ERROR_PRELUDE: &str = "@fieldwise_init\nstruct FillError(Movable):\n    pass\n\n@fieldwise_init\nstruct OtherError(Movable):\n    pass\n\nstruct Box[T: Movable & Deinitable]:\n    var v: Self.T\n\n    def __init__[E: Movable, //](out self, f: Some[def(Int) raises E -> Self.T]) raises E:\n        self.v = f(1)\n\ndef f(i: Int) raises FillError -> Int:\n    raise FillError()\n\n";

#[test]
fn an_applied_construction_raises_its_initializers_solved_error() {
    for call in ["Array[Int, 4](fill_with=f)[0]", "Box[Int](f).v", "Box(f).v"] {
        ok_std(&format!(
            "{FILL_ERROR_PRELUDE}def g() raises FillError -> Int:\n    return {call}\n"
        ));
        let e = err_std(&format!(
            "{FILL_ERROR_PRELUDE}def g() raises OtherError -> Int:\n    return {call}\n"
        ));
        assert!(
            matches!(&e, TypeError::RaiseTypeMismatch { found, .. } if found == "FillError"),
            "{call}: got {e:?}"
        );
    }
}

#[test]
fn rejects_error_constructor_with_non_writable() {
    let e = err_std("struct NotWritable:\n    pass\n\nvar e: Error = Error(NotWritable())\n");
    assert!(matches!(e, TypeError::BadCall { .. }), "got {e:?}");
}

#[test]
fn except_binding_is_scoped_to_its_clause() {
    // `e` from `except e:` does not leak past the try statement.
    let e = err_std("try:\n    raise \"x\"\nexcept e:\n    pass\nvar leaked: Error = e\n");
    assert_eq!(e, TypeError::UndefinedVariable("e".into()));
}

// --- Imports (parsed, not resolved) ---

#[test]
fn import_statements_are_accepted_as_no_ops() {
    // Imports type-check (they are no-ops); real code alongside still runs.
    ok("import mypackage.mymodule as mm\nfrom other import a, b as c\nvar x: Int = 3\n");
}

#[test]
fn imported_names_are_not_made_available() {
    // Since imports are not resolved, an imported name is still undefined.
    let e = err("from mymodule import foo\nvar x: Int = foo\n");
    assert_eq!(e, TypeError::UndefinedVariable("foo".into()));
}

// --- print ---

#[test]
fn accepts_print_of_various_values() {
    ok_std(
        "@fieldwise_init\nstruct P(Writable):\n    var x: Int\n    def write_to(self, mut writer: Some[Writer]):\n        writer.write(self.x)\n\nprint(1, \"a\", True, 3.5, NoneType(), P(5))\nprint()\n",
    );
}

#[test]
fn rejects_printing_a_function() {
    // Upstream's text: a `print` argument that is not `Writable` is a bad
    // call naming the conformance, not a type mismatch.
    let e = err("def f() -> Int:\n    return 1\n\ndef main():\n    print(f)\n");
    assert!(
        matches!(&e, TypeError::BadCall { func, reason } if func == "print" && reason.contains("'Writable'")),
        "got {e:?}"
    );
}

// --- Builtins: StringLiteral / abs / min / max / round / len ---

#[test]
fn accepts_string_and_numeric_builtins() {
    ok_std(
        "var s: String = \"n=\" + String(42)\nvar a: Int = abs(-7)\nvar f: Float64 = abs(-2.5)\nvar lo: Int = min(3, 8)\nvar hi: Float64 = max(1.0, 2.0)\nvar r: Float64 = round(3.7)\n",
    );
}

#[test]
fn abs_preserves_the_numeric_type() {
    // abs of a Float64 stays Float64 (would fail to bind to Int if it returned Int).
    ok("var x: Float64 = 1.5\nvar y: Float64 = abs(x)\n");
    let e = err("var x: Float64 = 1.5\nvar y: Int = abs(x)\n");
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn rejects_stringify_of_non_stringable() {
    let e = err_std("def f() -> Int:\n    return 1\n\nvar s: String = String(f)\n");
    assert!(matches!(e, TypeError::BadCall { .. }), "got {e:?}");
}

#[test]
fn rejects_len_of_non_string() {
    // Upstream's text: `len` over a non-`Sized` operand has no matching
    // function. (An `Int` is a `SIMD` scalar, so `len(5)` is one.)
    let e = err("var n: Int = len(True)\n");
    assert!(
        matches!(&e, TypeError::BadCall { func, .. } if func == "len"),
        "got {e:?}"
    );
}

#[test]
fn rejects_min_mixing_concrete_types() {
    let e = err_std("var i: Int = 1\nvar u: UInt = UInt(2)\nvar m: Int = min(i, u)\n");
    assert!(matches!(e, TypeError::BadCall { .. }), "got {e:?}");
}

#[test]
fn rejects_round_of_an_int() {
    // `std.math.round[T: Roundable]` returns `Int` for an integer, which
    // does not convert implicitly to `Float64`, as at the pin.
    let e = err_std("var r: Float64 = round(5)\n");
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn rejects_builtin_arity_mismatch() {
    // `abs` is `std.math`'s one-argument library function. (`min(1)` is
    // upstream's `min(x, *ys)`, so it is no arity error.)
    let e = err("var a: Int = abs(1, 2)\n");
    assert!(
        matches!(&e, TypeError::ArityMismatch { name, .. } if name == "abs"),
        "got {e:?}"
    );
}

// --- List (Step 1: construction / read / iterate / len) ---

#[test]
fn accepts_list_construction_forms() {
    ok(
        "var a: List[Int] = [1, 2, 3]\nvar b: List[Int] = List[Int](capacity=2)\nvar c: List[Int] = List[Int]()\n",
    );
    // `List` has no collector of its elements, so the pin rejects them as
    // constructor arguments.
    let elements = err("var b: List[Int] = List[Int](1, 2)\n");
    assert!(
        matches!(&elements, TypeError::BadCall { func, .. } if func == "List"),
        "got {elements:?}"
    );
}

#[test]
fn infers_list_element_type_with_widening() {
    ok_std("var xs: List[Float64] = [1, 2.0, 3]\nvar ys: List[String] = [\"a\", \"b\"]\n");
}

#[test]
fn collection_display_holes_solve_through_the_literal_constructor() {
    ok_std(
        "from std.collections.set import Set\nvar inferred_list: List[_] = [1, 2]\nvar bare_list: List = [3, 4]\nvar first_deduces: List[_] = [1.5, 2]\nvar inferred_set: Set[_] = {1, 2}\nvar first_set: Set[_] = {1.5, 2}\nvar inferred_dict: Dict[_, _] = {\"one\": 1}\nvar value_hole: Dict[String, _] = {\"two\": 2}\n",
    );

    let empty = err_std("var empty: List[_] = []\n");
    assert!(
        matches!(&empty, TypeError::BadCall { func, reason }
            if func == "List" && reason.contains("cannot infer type parameter 'T'")),
        "got {empty:?}"
    );
    let converted = err_std("var k: List = [2, Int8(1)]\n");
    assert!(
        matches!(&converted, TypeError::BadCall { func, .. } if func == "List"),
        "got {converted:?}"
    );
    // The pin rejects the nested hole at the annotation itself (R3041);
    // here the display's construction misses.
    let nested = err_std("var nested: List[List[_]] = [[1, 2]]\n");
    assert!(
        matches!(&nested, TypeError::BadCall { func, .. } if func == "List"),
        "got {nested:?}"
    );
}

#[test]
fn accepts_len_index_and_iteration() {
    ok_std(
        "var xs: List[Int] = [10, 20, 30]\nvar n: Int = len(xs)\nvar first: Int = xs[0]\nvar sum: Int = 0\nfor x in xs:\n    sum = sum + x\n",
    );
}

#[test]
fn accepts_nested_and_struct_lists() {
    ok("var m: List[List[Int]] = [[1, 2], [3, 4]]\nvar v: Int = m[1][0]\n");
    ok(
        "@fieldwise_init\nstruct P:\n    var x: Int\n\nvar ps: List[P] = [P(1), P(2)]\nvar fx: Int = ps[0].x\n",
    );
}

#[test]
fn rejects_heterogeneous_list_literal() {
    let e = err("var xs: List[Int] = [1, \"a\"]\n");
    assert!(
        matches!(&e, TypeError::BadCall { func, .. } if func == "List"),
        "got {e:?}"
    );
}

#[test]
fn rejects_wrong_list_element_type() {
    let e = err("var xs: List[Int] = [1, True]\n");
    assert!(
        matches!(&e, TypeError::BadCall { func, .. } if func == "List"),
        "got {e:?}"
    );
}

#[test]
fn rejects_empty_inferred_list() {
    let e = err("var xs: List[Int] = List()\n");
    assert!(
        matches!(&e, TypeError::BadCall { func, reason }
            if func == "List" && reason.contains("cannot infer type parameter 'T'")),
        "got {e:?}"
    );
}

#[test]
fn rejects_uncontextualized_empty_list_literal() {
    let e = err("var xs = []\n");
    assert!(
        matches!(e, TypeError::CannotInferTypeParam { .. }),
        "got {e:?}"
    );
}

#[test]
fn rejects_non_int_list_index() {
    let e = err("var xs: List[Int] = [1, 2]\nvar y: Int = xs[True]\n");
    assert!(
        matches!(&e, TypeError::BadCall { func, .. } if func == "__getitem__"),
        "got {e:?}"
    );
}

// --- List (Steps 2 & 3: index-assign, append, pop) ---

#[test]
fn accepts_list_mutation() {
    ok(
        "var xs: List[Int] = List[Int]()\nxs.append(1)\nxs.append(2)\nxs[0] = 10\nvar last: Int = xs.pop()\n",
    );
}

#[test]
fn rejects_index_assign_wrong_type() {
    let e = err("var xs: List[Int] = [1]\nxs[0] = True\n");
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn rejects_append_wrong_type() {
    let e = err("var xs: List[Int] = [1]\nxs.append(True)\n");
    assert!(
        matches!(&e, TypeError::BadCall { func, .. } if func == "append"),
        "got {e:?}"
    );
}

#[test]
fn rejects_mutating_a_non_variable_list() {
    let e = err("List[Int]().append(3)\n");
    // The pin: "invalid use of mutating method on rvalue of type 'List[Int]'".
    assert!(
        matches!(&e, TypeError::BadCall { func, reason }
            if func == "append" && reason.contains("mutating method on rvalue")),
        "got {e:?}"
    );
}

#[test]
fn accepts_simd_lane_write() {
    // A SIMD lane write `v[i] = e` takes a splatting literal or a same-dtype scalar.
    ok_std(
        "var v: SIMD[DType.int32, 4] = SIMD[DType.int32, 4](1, 2, 3, 4)\nv[0] = 9\nv[1] = Int32(5)\nv[2] += 100\n",
    );
    // ...but not a value of the wrong element kind, nor a whole vector.
    assert!(matches!(
        err_std("var v: SIMD[DType.int32, 2] = SIMD[DType.int32, 2](1, 2)\nv[0] = True\n"),
        TypeError::TypeMismatch { .. }
    ));
    assert!(matches!(
        err_std(
            "var v: SIMD[DType.int32, 2] = SIMD[DType.int32, 2](1, 2)\nv[0] = SIMD[DType.int32, 2](1, 2)\n"
        ),
        TypeError::TypeMismatch { .. }
    ));
}

#[test]
fn rejects_unknown_list_method() {
    let e = err("var xs: List[Int] = [1]\nxs.frobnicate()\n");
    assert!(matches!(e, TypeError::NoSuchMethod { .. }), "got {e:?}");
}

#[test]
fn pop_returns_the_element_type() {
    ok_std("var xs: List[String] = [\"a\", \"b\"]\nvar s: String = xs.pop()\n");
}

// --- List (more methods: insert/remove/pop(i)/clear/reverse/extend/count/index) ---

#[test]
fn accepts_new_list_methods() {
    ok(
        "def main() raises:\n    var xs: List[Int] = [1, 2, 3]\n    xs.insert(1, 99)\n    xs.remove(2)\n    var m: Int = xs.pop(0)\n    xs.reverse()\n    var b: List[Int] = [4, 5]\n    xs.extend(b^)\n    var c: Int = xs.count(99)\n    var i: Int = xs.index(4)\n    xs.clear()\n",
    );
}

#[test]
fn count_and_index_work_on_a_temporary() {
    ok_std(
        "def main() raises:\n    var c: Int = List([1, 1, 2]).count(1)\n    var i: Int = List([3, 4, 5]).index(4)\n",
    );
}

#[test]
fn rejects_remove_on_non_equatable_elements() {
    let e = err(
        "@fieldwise_init\nstruct P:\n    var x: Int\n\nvar ps: List[P] = [P(1)]\nps.remove(P(1))\n",
    );
    assert!(
        matches!(&e, TypeError::BadCall { func, reason }
            if func == "remove" && reason.contains("conforms_to(T, Equatable)")),
        "got {e:?}"
    );
}

#[test]
fn rejects_extend_with_wrong_element_type() {
    // The bundled `List.extend` overloads report the mismatch as no match.
    let e = err_std("var a: List[Int] = [1]\nvar b: List[String] = [\"x\"]\na.extend(b)\n");
    assert!(
        matches!(
            e,
            TypeError::TypeMismatch { .. } | TypeError::BadCall { .. }
        ),
        "got {e:?}"
    );
}

#[test]
fn rejects_non_int_insert_index() {
    let e = err("var xs: List[Int] = [1]\nxs.insert(True, 2)\n");
    assert!(
        matches!(&e, TypeError::BadCall { func, .. } if func == "insert"),
        "got {e:?}"
    );
}

#[test]
fn rejects_count_on_a_non_variable_when_temporary_is_not_equatable() {
    // count needs equatable elements even for a temporary.
    let e = err(
        "@fieldwise_init\nstruct P(Copyable):\n    var x: Int\n\nvar ps: List[P] = [P(1)]\nvar c: Int = ps.copy().count(P(1))\n",
    );
    assert!(
        matches!(&e, TypeError::BadCall { func, reason }
            if func == "count" && reason.contains("conforms_to(T, Equatable)")),
        "got {e:?}"
    );
}

// --- Membership: in / not in ---

#[test]
fn accepts_membership_on_list_and_string() {
    ok_std(
        "var xs: List[Int] = [1, 2, 3]\nvar a: Bool = 2 in xs\nvar b: Bool = 5 not in xs\nvar s: String = \"hello\"\nvar c: Bool = \"ell\" in s\n",
    );
}

#[test]
fn membership_returns_bool() {
    let e = err("var xs: List[Int] = [1]\nvar n: Int = 1 in xs\n");
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn rejects_membership_on_non_container() {
    let e = err("var a: Bool = 1 in 5\n");
    assert!(matches!(e, TypeError::BadOperator { .. }), "got {e:?}");
}

#[test]
fn rejects_membership_element_type_mismatch() {
    let e = err("var xs: List[Int] = [1, 2]\nvar a: Bool = True in xs\n");
    assert!(
        matches!(&e, TypeError::BadCall { func, .. } if func == "__contains__"),
        "got {e:?}"
    );
}

#[test]
fn rejects_membership_on_non_equatable_list() {
    let e = err(
        "@fieldwise_init\nstruct P:\n    var x: Int\n\nvar ps: List[P] = [P(1)]\nvar a: Bool = P(1) in ps\n",
    );
    assert!(
        matches!(&e, TypeError::BadCall { func, reason }
            if func == "__contains__" && reason.contains("conforms_to(T, Equatable)")),
        "got {e:?}"
    );
}

// --- Member-write: place assignment + mut self ---

const MUTPT: &str = "@fieldwise_init\nstruct Point:\n    var x: Int\n    var y: Int\n\n";

#[test]
fn accepts_field_and_nested_place_writes() {
    ok_std(&format!(
        "{MUTPT}var p: Point = Point(1, 2)\np.x = 10\np.y = p.x + 1\n"
    ));
    ok_std(
        "@fieldwise_init\nstruct In:\n    var v: Int\n\n@fieldwise_init\nstruct Out:\n    var inner: In\n\nvar o: Out = Out(In(5))\no.inner.v = 100\n",
    );
    ok_std(&format!(
        "{MUTPT}var ps: List[Point] = [Point(1, 1)]\nps[0].x = 9\n"
    ));
}

#[test]
fn accepts_mut_self_method_and_mutation() {
    ok_std(
        "@fieldwise_init\nstruct Counter:\n    var n: Int\n\n    def inc(mut self):\n        self.n = self.n + 1\n\nvar c: Counter = Counter(0)\nc.inc()\n",
    );
}

#[test]
fn accepts_list_method_through_a_field() {
    ok(
        "@fieldwise_init\nstruct Bag:\n    var items: List[Int]\n\nvar b: Bag = Bag([1])\nb.items.append(2)\nb.items[0] = 9\n",
    );
}

#[test]
fn rejects_field_write_on_read_only_self() {
    let e = err(
        "@fieldwise_init\nstruct S:\n    var x: Int\n\n    def bad(self):\n        self.x = 9\n",
    );
    assert_eq!(e, TypeError::ImmutableSelf);
}

#[test]
fn rejects_mut_self_call_on_a_temporary() {
    let e = err_std(
        "@fieldwise_init\nstruct C:\n    var n: Int\n\n    def inc(mut self):\n        self.n = self.n + 1\n\nC(0).inc()\n",
    );
    // The pin: "invalid use of mutating method on rvalue of type 'C'".
    assert!(
        matches!(&e, TypeError::BadCall { func, reason }
            if func == "inc" && reason.contains("mutating method on rvalue")),
        "got {e:?}"
    );
}

#[test]
fn rejects_unknown_field_write() {
    let e = err(&format!("{MUTPT}var p: Point = Point(1, 2)\np.z = 3\n"));
    assert!(matches!(e, TypeError::NoSuchField { .. }), "got {e:?}");
}

#[test]
fn rejects_wrong_type_field_write() {
    let e = err(&format!("{MUTPT}var p: Point = Point(1, 2)\np.x = True\n"));
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn rejects_write_to_a_call_result() {
    let e = err(&format!(
        "{MUTPT}def mk() -> Point:\n    return Point(0, 0)\n\nmk().x = 5\n"
    ));
    // The pin: "expression must be mutable in assignment".
    assert_eq!(e, TypeError::ImmutableExpression);
}

// --- Augmented assignment ---

#[test]
fn accepts_augmented_assignment_forms() {
    ok_std("var i: Int = 0\ni += 1\ni -= 1\ni *= 2\ni //= 2\ni %= 3\ni **= 2\n");
    ok_std("var s: String = \"a\"\ns += \"b\"\n");
    ok_std(
        "@fieldwise_init\nstruct C:\n    var n: Int\n\n    def bump(mut self):\n        self.n += 1\n\nvar c: C = C(0)\nc.n += 5\n",
    );
    ok_std("var xs: List[Int] = [1, 2]\nxs[0] += 10\n");
}

#[test]
fn an_operators_display_operand_takes_the_dunders_parameter_type() {
    // `[1, 2.5]` has no type of its own, so `List[Float64]` takes it from
    // either side; a parameter no list literal constructs still takes none.
    let program = |element: &str| {
        format!(
            "struct A:\n    var n: Int\n\n    def __init__(out self):\n        self.n = 1\n\n    def __add__(self, o: {element}) -> Int:\n        return self.n\n\n    def __contains__(self, o: {element}) -> Bool:\n        return True\n\n    def __getitem__(self, o: {element}) -> Int:\n        return self.n\n\n"
        )
    };
    let uses = ["a + [1, 2.5]", "[1, 2.5] in a", "a[[1, 2.5]]"];
    let over = |element: &str, read: &str| {
        format!(
            "{}def main():\n    var a = A()\n    print({read})\n",
            program(element)
        )
    };
    for read in uses {
        ok_std(&over("List[Float64]", read));
        err_std(&over("String", read));
    }
}

#[test]
fn rejects_augmented_assignment_with_no_matching_inplace_dunder() {
    // `Int.__iadd__` takes an `Int`, which a `StringLiteral` does not become.
    // (A `FloatLiteral` does, through `SIMD`'s `@implicit` initializer whose
    // `comptime assert` rejects it only at elaboration.)
    let e = err_std("def main():\n    var i: Int = 10\n    i += \"a\"\n");
    assert!(e.to_string().contains("__iadd__"), "got {e:?}");
}

#[test]
fn rejects_augmented_assignment_bad_operands() {
    assert!(matches!(
        err("var i: Int = 1\ni += True\n"),
        TypeError::BadOperator { .. }
    ));
    assert_eq!(err("x += 1\n"), TypeError::UndefinedVariable("x".into()));
}

#[test]
fn rejects_augmented_assignment_on_read_only_self() {
    let e = err(
        "@fieldwise_init\nstruct S:\n    var x: Int\n\n    def bad(self):\n        self.x += 1\n",
    );
    assert_eq!(e, TypeError::ImmutableSelf);
}

// --- Float64 / SIMD unification ---

#[test]
fn float64_and_simd_float64_1_are_the_same_type() {
    // Interchangeable both ways, since Float64 == SIMD[DType.float64, 1].
    ok("var a: Float64 = 3.0\nvar b: SIMD[DType.float64, 1] = a\nvar c: Float64 = b\n");
}

#[test]
fn accepts_float64_vectors_and_lane_ops() {
    ok_std(
        "var v: SIMD[DType.float64, 4] = SIMD[DType.float64, 4](1.0, 2.0, 3.0, 4.0)\nvar d: SIMD[DType.float64, 4] = v + v\nvar q: SIMD[DType.float64, 4] = v / SIMD[DType.float64, 4](2.0)\nvar lane: Float64 = v[2]\nv[0] = 9.0\nv[1] += 1.0\nvar m: SIMD[DType.bool, 4] = v.lt(d)\n",
    );
}

#[test]
fn float64_scalar_splats_into_a_float64_vector() {
    ok_std(
        "var a: Float64 = 2.0\nvar v: SIMD[DType.float64, 2] = SIMD[DType.float64, 2](1.0, 2.0)\nvar w: SIMD[DType.float64, 2] = v + a\nv[0] = a\n",
    );
}

#[test]
fn rejects_float64_vector_dtype_mismatch() {
    // A float32 scalar does not splat into a float64 vector (distinct dtypes).
    let e = err_std(
        "var v: SIMD[DType.float64, 2] = SIMD[DType.float64, 2](1.0, 2.0)\nvar w: SIMD[DType.float64, 2] = v + Float32(1.0)\n",
    );
    assert!(matches!(e, TypeError::BadOperator { .. }), "got {e:?}");
}

// --- Inferred `var` (type from the initializer) ---

#[test]
fn accepts_inferred_var_and_uses_its_type() {
    // The inferred type flows to later uses (Int arithmetic, String concat, List).
    ok_std("var n = 40\nvar m: Int = n + 2\n");
    ok_std("var s = \"hi\"\nvar t: String = s + \"!\"\n");
    // An uncontextualized display types as `Array` (registered only in
    // linked programs), so the List flow uses the contextual path here.
    ok_std("var xs: List[Int] = [1, 2, 3]\nxs.append(4)\nvar k: Int = xs[0]\n");
    ok_std("var f = 3.5\nvar g: Float64 = f * 2.0\n");
}

#[test]
fn inferred_var_rejects_wrong_later_use() {
    // `n` is inferred `Tuple[Int, Int]`, which is not a condition.
    let e = err("var n = (5, 6)\nif n:\n    pass\n");
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn accepts_inferred_var_of_a_closure() {
    // A capture-list closure is a value of its storage struct, as at the pin.
    ok(
        "def outer():\n    var n = 1\n    def inner() {n} -> Int:\n        return n\n    var f = inner\n    _ = f()\n",
    );
}

/// The uses the check recorded on the storage of each closure
/// `name` declares outside the bundled library, in source order: its
/// binders' names.
fn closure_uses(source: &str, name: &str) -> Vec<Vec<String>> {
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    checked
        .tables()
        .statements
        .iter()
        .filter_map(|node| match &node.op {
            mojito::checked::CheckedStmtOp::Def(def)
                if def.name == name && !from_library(node.module.as_deref()) =>
            {
                let uses = def
                    .storage
                    .as_ref()
                    .and_then(|storage| storage.uses.as_ref())
                    .expect("the check recorded the closure's uses");
                let binders = uses
                    .binders
                    .and_then(|list| list.dyn_cast::<GeneratorType>(program.context()));
                Some(binders.map_or_default(|list| {
                    list.params
                        .pogs
                        .iter()
                        .map(|pog| pog.name.clone())
                        .collect()
                }))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn closure_uses_are_the_enclosing_binders_its_body_names() {
    // As upstream's `usesFromAbove`: `body` reads the enclosing `n`, and
    // `sig` names only its own `m`, which is no use from above.
    let source = "def frame[n: Int](v: Int) -> Int:\n    var x = v\n    def body() {var x} -> Int:\n        return x + n\n    def sig[m: Int](y: Int) {var x} -> Int:\n        return x + m + y\n    return body() + sig[7](1)\n";
    assert_eq!(closure_uses(source, "body"), [vec!["n".to_string()]]);
    assert_eq!(closure_uses(source, "sig"), [Vec::<String>::new()]);
}

#[test]
fn closure_naming_a_callable_binder_takes_it_as_a_storage_binder() {
    // A `def`'s callable binder `f` is a function symbol in its instance,
    // so the storage is applied to it as to any binder its body names.
    let source = "def seven() -> Int:\n    return 7\n\ndef callable_frame[f: def() thin -> Int](v: Int) -> Int:\n    var x = v\n    def body() {var x} -> Int:\n        return x + f()\n    return body()\n";
    assert_eq!(closure_uses(source, "body"), [vec!["f".to_string()]]);
}

#[test]
fn closure_uses_a_comptime_for_index_it_reads() {
    let source = "def looped(v: Int) -> Int:\n    var x = v\n    var total = 0\n    comptime for i in range(3):\n        def body() {var x} -> Int:\n            return x + i\n        total += body()\n    return total\n";
    let uses = closure_uses(source, "body");
    assert!(
        matches!(uses.as_slice(), [binders] if binders.len() == 1),
        "{uses:?}"
    );
}

#[test]
fn rejects_two_closures_in_one_binding() {
    // Each closure is its own storage type.
    let e = err(
        "def outer():\n    var n = 1\n    def a() {var n} -> Int:\n        return n\n    def b() {var n} -> Int:\n        return n\n    var g = a\n    g = b\n",
    );
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn accepts_inferred_nominal_range() {
    ok("var r = range(5)\nvar n: Int = len(r)\n");
}

// --- Tuples ---

#[test]
fn accepts_tuple_annotated_inferred_and_indexed() {
    ok_std(
        "var t: Tuple[Int, Float64, String] = (1, 2.5, \"hi\")\nvar a: Int = t[0]\nvar b: Float64 = t[1]\nvar c: String = t[2]\n",
    );
    ok_std("var u = (10, 20)\nvar first: Int = u[0]\n");
    ok_std(
        "def stats() -> Tuple[Int, Int]:\n    return (512, 4)\n\nvar s = stats()\nvar p: Int = s[0]\n",
    );
}

#[test]
fn tuple_element_coercion_materializes_literals() {
    // `(1, 2)` fits `Tuple[Float64, Float64]` element-wise.
    ok_std("var t: Tuple[Float64, Float64] = (1, 2)\n");
}

#[test]
fn tuple_display_materializes_before_implicit_conversion() {
    // `(1, 2)` deduces `Tuple[Int, Int]`, which `Optional`'s `@implicit`
    // initializer takes only when the payload is that type.
    ok_std("def main():\n    var x: Optional[Tuple[Int, Int]] = (1, 2)\n");
    assert!(matches!(
        err_std("def main():\n    var x: Optional[Tuple[Int8, Int8]] = (1, 2)\n"),
        TypeError::TypeMismatch { .. }
    ));
}

#[test]
fn accepts_tuple_constructors_and_structural_operations() {
    ok_std("var inferred = Tuple(1, \"one\")\nvar typed = Tuple[Float64, String](2, \"two\")\n");
    ok_std(
        "var pair = 1, \"one\"\nvar n: Int = len(pair)\nvar has: Bool = 1 in pair\nvar lacks: Bool = 9 not in pair\n",
    );
    ok_std(
        "var a = Tuple(1, 2)\nvar b = Tuple(1, 3)\nvar eq: Bool = a == b\nvar lt: Bool = a < b\nvar ge: Bool = b >= a\n",
    );
    ok_std(
        "var pair = Tuple(1, String(\"one\"))\nvar flipped: Tuple[String, Int] = pair.reverse()\nvar joined: Tuple[Int, String, Bool] = pair.concat(Tuple(True))\n",
    );
}

#[test]
fn consuming_tuple_transforms_copy_only_implicitly_copyable_places() {
    ok_std(
        "def main():\n    var pair = Tuple(1, 2)\n    var suffix = Tuple(3)\n    var reversed = pair.reverse()\n    var joined = pair.concat(suffix)\n    print(pair, suffix, reversed, joined)\n",
    );

    let source = "@fieldwise_init\nstruct Token(Movable, Deinitable):\n    var id: Int\n\ndef main():\n    var pair = Tuple(Token(1), Token(2))\n    var reversed = pair.reverse()\n    print(reversed[0].id)\n";
    assert!(matches!(err_std(source), TypeError::NonCopyable { .. }));

    ok_std(
        "@fieldwise_init\nstruct Token(Movable, Deinitable):\n    var id: Int\n\ndef main():\n    var pair = Tuple(Token(1), Token(2))\n    var reversed = pair^.reverse()\n    print(reversed[0].id)\n",
    );
}

#[test]
fn public_tuple_satisfies_comparable() {
    // `Tuple` is the bundled stdlib's struct, so its conformance needs the
    // standard library linked.
    ok_std(
        "def ordered[T: Comparable](left: T, right: T) -> Bool:\n    return left < right\n\ndef main():\n    print(ordered(Tuple(1, 2), Tuple(1, 3)))\n",
    );
}

#[test]
fn implicitly_copied_tuple_transform_receivers_consume_the_copy() {
    let source = "def main():\n    var pair = Tuple(1, 2)\n    var suffix = Tuple(3)\n    var reversed = pair.reverse()\n    var joined = pair.concat(suffix)\n    print(pair, suffix, reversed, joined)\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    assert_eq!(copied_consumed_receivers(checked), ["reverse", "concat"]);
}

#[test]
fn a_struct_subscript_over_int_takes_no_other_indexer() {
    // `Row`'s subscripts take an `Int`, which the pin converts no other
    // `Indexer` to ("value passed to 'i' cannot be converted from 'Offset'
    // to 'Int'"); the bundled `List` declares upstream's `Some[Indexer]`
    // overloads, which take one as it is.
    let program = |container: &str| {
        format!(
            "@fieldwise_init\nstruct Offset(Indexer):\n    var value: Int\n    def __mlir_index__(self) -> __mlir_type.index:\n        return self.value.__mlir_index__()\n\nstruct Row:\n    var items: List[Int]\n    def __init__(out self):\n        self.items = [3, 7, 11]\n    def __getitem__(self, i: Int) -> Int:\n        return self.items[i]\n    def __setitem__(mut self, i: Int, v: Int):\n        self.items[i] = v\n\ndef main():\n    var values = {container}\n    values[Offset(1)] = 9\n    print(values[Offset(1)])\n"
        )
    };
    let error = err_std(&program("Row()")).to_string();
    assert!(
        error.contains("__getitem__") || error.contains("__setitem__"),
        "{error}"
    );
    ok_std(&program("[3, 7, 11]"));
}

#[test]
fn checked_calls_mark_ordinary_and_parameterized_implicit_receiver_copies() {
    let source = "@fieldwise_init\nstruct Counter(ImplicitlyCopyable):\n    var value: Int\n    def take(deinit self) -> Int:\n        return self.value\n    def take_param[n: Int](deinit self) -> Int:\n        return self.value + n\n\ndef main():\n    var counter = Counter(40)\n    print(counter.take())\n    print(counter.take_param[2]())\n    print(counter.value)\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    assert_eq!(copied_consumed_receivers(checked), ["take", "take_param"]);
    assert!(own_expressions(checked).any(|expression| {
        matches!(expression.op, mojito::checked::CheckedOp::Invoke { .. })
            && expression
                .op
                .callee()
                .is_some_and(|callee| callee.param_decls.is_some())
    }));
}

#[test]
fn read_temporaries_record_register_passability() {
    // A `read` temporary of a register-passable type (the literal `3` the
    // `Int` construction reads) is passed by value, and a memory-only one
    // (`String("ab")`) by address (`ImplicitOp::Read`). The free calls
    // binding them record their parameters' `read` convention
    // (`CheckedCallee::conventions`), which lowering reads them by.
    let source = "def show(s: String) -> Int:\n    return s.byte_length()\n\ndef bump(x: Int) -> Int:\n    return x + 1\n\ndef main():\n    print(show(String(\"ab\")))\n    print(bump(Int(3)))\n";
    let program = checked_with_std(source).expect("check");
    let (ctx, checked) = (program.context(), program.checked());
    let read_temporaries = own_expressions(checked)
        .filter_map(|expression| match &expression.op {
            mojito::checked::CheckedOp::Implicit {
                op: mojito::checked::ImplicitOp::Read { by_address, .. },
                ..
            } => Some((expression.ty, !by_address)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        read_temporaries
            .iter()
            .any(|(ty, by_value)| { ty.is_some_and(|ty| ty.is_nominal_string(ctx)) && !by_value }),
        "{read_temporaries:#?}"
    );
    assert!(
        read_temporaries
            .iter()
            .any(|(ty, by_value)| ty.is_some_and(|ty| ty.is_int(ctx)) && *by_value),
        "{read_temporaries:#?}"
    );
    let reads_its_argument = |callee: &str| {
        own_expressions(checked).any(|expression| {
            matches!(&expression.op, mojito::checked::CheckedOp::Call { name, .. } if name == callee)
                && expression
                    .op
                    .callee()
                    .and_then(|callee| callee.conventions.as_ref())
                    .is_some_and(|conventions| {
                        conventions.iter().any(|argument| {
                            argument.source
                                == mojito::checked::CheckedCallArgumentSource::Positional(0)
                                && argument.convention.is_none()
                        })
                    })
        })
    };
    assert!(reads_its_argument("show") && reads_its_argument("bump"));
}

#[test]
fn parameter_valued_conditions_mark_their_conditionals_comptime() {
    // `flag` and `n > 0` are parameter values; a call of an ordinary `def`
    // and an `and` are run-time values, as the pin's `getIfPValue` has them.
    let source = "def is_zero(n: Int) -> Bool:\n    return n == 0\n\ndef pick[flag: Bool, n: Int]() -> Int:\n    var a = 1 if flag else 2\n    var b = 3 if n > 0 else 4\n    var c = 5 if is_zero(n) else 6\n    var d = 7 if flag and n > 0 else 8\n    return a + b + c + d\n\ndef main():\n    print(pick[True, 1]())\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    let marked: Vec<bool> = own_expressions(checked)
        .filter_map(|expression| match &expression.op {
            mojito::checked::CheckedOp::IfExpr { comptime, .. } => Some(comptime.is_some()),
            _ => None,
        })
        .collect();
    assert_eq!(marked, [true, true, false, false]);
}

#[test]
fn conditional_merge_follows_find_common_type() {
    // The literal arm converts one way, to `Float64`.
    ok_std("def main():\n    var c = True\n    var x = 1 if c else Float64(2)\n    print(x)\n");
    // Each literal arm converts to the other's materialization target.
    let error =
        err_std("def main():\n    var c = True\n    var x = 1 if c else 2.5\n    print(x)\n");
    assert!(
        format!("{error:?}").contains("AmbiguousMerge"),
        "got {error:?}"
    );
}

#[test]
fn conditional_under_contextual_type_converts_each_arm() {
    // Every arm converts to the annotation, so each converts and the
    // conditional is of the annotated type, as at the pin.
    ok_std(
        "def main():\n    var c = False\n    var o: Optional[String] = String(\"a\") if c else None\n    print(o.__bool__())\n",
    );
    // An arm that does not convert leaves the ordinary merge, which fails.
    let error = err_std(
        "def main():\n    var c = False\n    var o: Optional[Float32] = Float32(0.5) if c else String(\"x\")\n    print(o.__bool__())\n",
    );
    assert!(
        format!("{error:?}").contains("IncompatibleMerge"),
        "got {error:?}"
    );
    // A call argument is no contextual site: the arms merge first.
    let error = err_std(
        "def f(o: Optional[String]):\n    pass\n\ndef main():\n    var c = False\n    f(String(\"a\") if c else None)\n",
    );
    assert!(
        format!("{error:?}").contains("IncompatibleMerge"),
        "got {error:?}"
    );
}

#[test]
fn display_argument_to_generic_constructor_constructs_its_parameter() {
    // The display is its literal constructor's call at the solved
    // `List[String]`, checked against that type last, so the display's
    // construction is `List[String](a, b, __list_literal__=None)`, not the
    // bare `Array` literal a solving inference would have left.
    let source = "struct W[K: Copyable & Deinitable]:\n    var keys: List[Self.K]\n\n    def __init__(out self, var keys: List[Self.K], n: Optional[Int]):\n        self.keys = keys^\n\ndef main():\n    var w = W[String](['a', 'b'], None)\n    print(len(w.keys))\n";
    let program = checked_with_std(source).expect("check");
    let (ctx, checked) = (program.context(), program.checked());
    let constructions = own_expressions(checked)
        .filter(|expression| expression.op.callee().is_some_and(|callee| callee.display))
        .map(|expression| {
            (
                expression
                    .op
                    .callee()
                    .and_then(|callee| callee.target.clone()),
                expression.ty.map(|ty| spelled(ctx, ty)),
            )
        })
        .collect::<Vec<_>>();
    assert!(
        constructions.iter().any(|(target, ty)| {
            target
                .as_deref()
                .is_some_and(|target| target.starts_with("List.__init__"))
                && ty.as_deref() == Some("List[String]")
        }),
        "{constructions:#?}"
    );
}

#[test]
fn losing_overload_probe_leaves_no_compile_time_argument_fact() {
    // `kind[T]` is probed first and tries `n` as a type; the winning
    // `kind[n]` passes `n` as a runtime value node, while `kind[T]`'s
    // value-shaped `T` is the type attribute binding recorded.
    let source = "def kind[T: AnyType](a: Int) -> Int:\n    return a\n\ndef kind[n: Int](a: Float64) -> Int:\n    return n\n\ndef both[n: Int, T: AnyType](a: Float64) -> Int:\n    return kind[T](1) + kind[n](a)\n\ndef main():\n    print(both[5, Int](1.0))\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    let kind_arguments = bracket_arguments(checked, "kind");
    assert!(
        kind_arguments.iter().any(|arguments| matches!(
            arguments.as_slice(),
            [mojito::checked::CheckedParamArg::Attribute {
                value: Some(PayloadTyArg::Ty(_)),
                ..
            }]
        )),
        "{kind_arguments:#?}"
    );
    assert!(
        kind_arguments.iter().any(|arguments| matches!(
            arguments.as_slice(),
            [mojito::checked::CheckedParamArg::Value(_)]
        )),
        "{kind_arguments:#?}"
    );
}

#[test]
fn value_shaped_origin_argument_is_an_attribute() {
    let source = "def keep[o: ImmOrigin](n: Int) -> Int:\n    return n\n\ndef run(x: Int):\n    print(keep[origin_of(x)](1))\n\ndef main():\n    run(1)\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    let keep_arguments = bracket_arguments(checked, "keep");
    assert!(
        matches!(
            keep_arguments.as_slice(),
            [arguments] if matches!(
                arguments.as_slice(),
                [mojito::checked::CheckedParamArg::Attribute {
                    value: Some(PayloadTyArg::Origin(_)),
                    ..
                }]
            )
        ),
        "{keep_arguments:#?}"
    );
}

#[test]
fn checked_call_holds_one_parameter_per_declaration() {
    // The checked call carries its bracket arguments per declared
    // parameter, in declaration order, as upstream's op holds one attribute
    // per declaration: keywords written out of order land in their
    // declarations' slots, an omitted one is an empty slot, and a pack
    // holds each of its elements, after its inferred list binder
    // (`Ts.values`).
    let source = "def g[a: Int, b: Int = 4, c: Int = 5]() -> Int:\n    return a + b + c\n\ndef p[*Ts: AnyType, n: Int = 1]() -> Int:\n    return n\n\ndef main():\n    print(g[c=3, a=1]())\n    print(p[Int, Bool, n=2]())\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    let named = |parameter: &mojito::checked::CheckedParameter| -> Vec<String> {
        parameter
            .arguments
            .iter()
            .map(|argument| match argument {
                mojito::checked::CheckedParamArg::Named { name, .. } => name.clone(),
                _ => String::new(),
            })
            .collect()
    };
    let g = declared_parameters(checked, "g");
    let [g] = g.as_slice() else {
        panic!("{g:#?}");
    };
    assert_eq!(
        g.iter().map(named).collect::<Vec<_>>(),
        [vec!["a".to_string()], vec![], vec!["c".to_string()]],
        "{g:#?}"
    );
    let p = declared_parameters(checked, "p");
    let [p] = p.as_slice() else {
        panic!("{p:#?}");
    };
    assert_eq!(
        p.iter().map(named).collect::<Vec<_>>(),
        [
            vec![],
            vec![String::new(), String::new()],
            vec!["n".to_string()]
        ],
        "{p:#?}"
    );
}

#[test]
fn explicit_origin_argument_binds_its_binders_declared_slot() {
    // A function's checked list declares its origin binders in place, so a
    // bracket's origin argument is recorded by its binder's declaration,
    // in declared order, whatever slot the bracket spells it in; an
    // inferred origin binder, and the implicit `_mlir_origin` binder ahead
    // of each origin binder, is an empty slot.
    let source = "def f[o: ImmOrigin, n: Int]() -> Int:\n    return n\n\ndef g[o: ImmOrigin, //, k: Int](p: Pointer[Int, o]) -> Int:\n    return p[] + k\n\ndef main():\n    var x = 4\n    print(f[ImmStaticOrigin, 3]())\n    print(f[n=5, o=ImmStaticOrigin]())\n    print(g[2](Pointer(to=x)))\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    let declarations = |parameters: &[mojito::checked::CheckedParameter]| {
        parameters
            .iter()
            .map(|parameter| {
                (
                    parameter.declaration.clone(),
                    parameter
                        .arguments
                        .iter()
                        .map(|argument| {
                            let argument = match argument {
                                mojito::checked::CheckedParamArg::Named { value, .. } => &**value,
                                argument => argument,
                            };
                            matches!(
                                argument,
                                mojito::checked::CheckedParamArg::Attribute {
                                    value: Some(PayloadTyArg::Origin(_)),
                                    ..
                                }
                            )
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>()
    };
    let f = declared_parameters(checked, "f");
    assert_eq!(f.len(), 2, "{f:#?}");
    for call in &f {
        assert_eq!(
            declarations(call),
            [
                (Some("$_mlir_origin_o".to_string()), vec![]),
                (Some("o".to_string()), vec![true]),
                (Some("n".to_string()), vec![false])
            ],
            "{call:#?}"
        );
    }
    let g = declared_parameters(checked, "g");
    let [g] = g.as_slice() else {
        panic!("{g:#?}");
    };
    assert_eq!(
        declarations(g),
        [
            (Some("$_mlir_origin_o".to_string()), vec![]),
            (Some("o".to_string()), vec![]),
            (Some("k".to_string()), vec![false])
        ],
        "{g:#?}"
    );
}

#[test]
fn callable_type_origin_binder_scopes_over_its_own_signature() {
    // `o` is the callable type's own binder: a struct argument in its
    // signature names it, as upstream scopes a `def[...]` list over the
    // signature it declares.
    let source = "def read[o: ImmOrigin](p: Pointer[Int, o]) -> Int:\n    return p[]\n\ndef call_it[f: def[o: ImmOrigin](Pointer[Int, o]) thin -> Int]() -> Int:\n    var x = 7\n    return f(Pointer(to=x))\n\ncomptime Reader = def[T: AnyType, o: ImmOrigin](Pointer[T, o]) thin -> Int\n\ndef main():\n    print(call_it[read]())\n";
    checked_with_std(source).expect("check");
}

/// The declared compile-time parameters of every checked call of `callee`.
fn declared_parameters(
    checked: &mojito::checked::CheckedProgram,
    callee: &str,
) -> Vec<Vec<mojito::checked::CheckedParameter>> {
    checked
        .expressions()
        .iter()
        .filter_map(|expression| match &expression.op {
            mojito::checked::CheckedOp::Call {
                name, param_args, ..
            } if name == callee => Some(param_args.clone()),
            _ => None,
        })
        .collect()
}

/// The bracket arguments of every checked call of `callee`, in the order
/// of the parameters they bind.
fn bracket_arguments(
    checked: &mojito::checked::CheckedProgram,
    callee: &str,
) -> Vec<Vec<mojito::checked::CheckedParamArg>> {
    declared_parameters(checked, callee)
        .iter()
        .map(|parameters| {
            mojito::checked::bracket_arguments(parameters)
                .cloned()
                .collect()
        })
        .collect()
}

#[test]
fn tuple_comparison_requires_the_same_tuple_self_type() {
    assert!(matches!(
        err("var result = Tuple(1) == Tuple(1, 2)\n"),
        TypeError::BadOperator { .. }
    ));
    assert!(matches!(
        err("var result = Tuple[Int](1) < Tuple[UInt](1)\n"),
        TypeError::BadOperator { .. }
    ));
}

#[test]
fn rejects_bad_typed_tuple_construction() {
    // The bundled `Tuple` constructor reports a missing element as no match.
    assert!(matches!(
        err_std("var t = Tuple[Int, String](1)\n"),
        TypeError::ArityMismatch { .. } | TypeError::BadCall { .. }
    ));
    assert!(matches!(
        err_std("var t = Tuple[Int](\"wrong\")\n"),
        TypeError::TypeMismatch { .. } | TypeError::BadCall { .. }
    ));
}

#[test]
fn rejects_tuple_wrong_element_type() {
    let e = err_std("var t: Tuple[Int, Int] = (1, True)\n");
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn rejects_runtime_tuple_index() {
    // `Tuple`'s subscript is its `__getitem_param__`, whose index is a
    // parameter, as the pin's "cannot use a dynamic value in a parameter list".
    let e = err_std("var t: Tuple[Int, String] = (1, \"x\")\nvar i: Int = 0\nvar y = t[i]\n");
    assert!(
        matches!(&e, TypeError::BadCall { func, reason }
            if func == "__getitem_param__"
                && reason.contains("cannot use a dynamic value in a parameter list")),
        "got {e:?}"
    );
}

#[test]
fn rejects_out_of_range_tuple_index() {
    let e = err("var t = (1, 2)\nvar y = t[5]\n");
    assert!(
        matches!(&e, TypeError::TypeMismatch { context, .. } if context == "tuple index"),
        "got {e:?}"
    );
}

#[test]
fn rejects_tuple_element_write() {
    // Tuples are immutable — no element assignment.
    let e = err("var t = (1, 2)\nt[0] = 9\n");
    assert!(
        matches!(
            e,
            TypeError::NotIndexable(_) | TypeError::InvalidAssignTarget(_)
        ),
        "got {e:?}"
    );
}

// --- Function-argument forms ---

#[test]
fn flags_advanced_parameter_forms_as_unsupported() {
    let src = "def f(out x: Int, out y: Int):\n    x = 1\n    y = 2\n";
    assert!(
        matches!(err(src), TypeError::Unsupported(_)),
        "expected Unsupported for: {src}"
    );
}

#[test]
fn kwargs_collect_unknown_keywords_and_check_values() {
    ok("def f(x: Int, var **opts: Int):\n    pass\n\nf(1, a=2, b=3)\n");
    assert!(matches!(
        err("def f(var **opts: Int):\n    pass\n\nf(a=\"wrong\")\n"),
        TypeError::TypeMismatch { .. }
    ));
    assert!(matches!(
        err("def f(x: Int, var **opts: Int):\n    pass\n\nf(x=1, x=2)\n"),
        TypeError::BadCall { .. }
    ));
}

#[test]
fn transferred_string_dict_can_forward_keyword_arguments() {
    ok(
        "def target(prefix: Int, var **options: Int):\n    pass\n\ndef relay(var **options: Int):\n    target(prefix=7, **options^)\n\nrelay(left=20, right=22)\n",
    );
    assert!(matches!(
        err_std(
            "def target(var **options: StringLiteral):\n    pass\n\ndef relay(var **options: Int):\n    target(**options^)\n"
        ),
        TypeError::UnresolvedArgumentParameter { callee, from, .. }
            if callee == "target" && from == "Int"
    ));
}

#[test]
fn generic_and_method_kwargs_share_collection_and_forwarding_checks() {
    ok_std(
        "def generic_size[T: Copyable & Movable & Deinitable](var **options: T) -> Int:\n    return 0\n\n@fieldwise_init\nstruct Counter:\n    var bias: Int\n    def size[T: Copyable & Movable & Deinitable](self, var **options: T) -> Int:\n        return self.bias\n    def relay(self, var **options: Int) -> Int:\n        return self.size(**options^)\n    @staticmethod\n    def static_size[T: Copyable & Movable & Deinitable](var **options: T) -> Int:\n        return 0\n\ndef main():\n    var counter = Counter(10)\n    print(generic_size(first=1, second=2))\n    print(counter.size(left=\"a\", right=\"b\"))\n    print(counter.relay(one=1, two=2, three=3))\n    print(Counter.static_size(a=1, b=2, c=3, d=4))\n",
    );
    assert!(matches!(
        err(
            "def generic_size[T: Copyable & Movable & Deinitable](var **options: T) -> Int:\n    return 0\n\nvar value = generic_size(first=1, second=\"wrong\")\n"
        ),
        TypeError::TypeMismatch { .. }
    ));
    assert!(matches!(
        err_std(
            "@fieldwise_init\nstruct Counter:\n    var bias: Int\n    def size(self, var **options: StringLiteral) -> Int:\n        return self.bias\n\nvar counter = Counter(0)\nvar value = counter.size(first=1)\n"
        ),
        TypeError::BadCall { .. } | TypeError::TypeMismatch { .. }
    ));
    assert!(matches!(
        err(
            "@fieldwise_init\nstruct Counter:\n    var bias: Int\n    def size(self, var **options: Int) -> Int:\n        return self.bias\n\nvar counter = Counter(0)\nvar value = counter.size(first=1, first=2)\n"
        ),
        TypeError::BadCall { .. }
    ));
    assert!(matches!(
        err_std(
            "@fieldwise_init\nstruct Counter:\n    var bias: Int\n    def fail(self, var **options: Int) raises -> Int:\n        raise \"failed\"\n\ndef call(counter: Counter) -> Int:\n    return counter.fail(code=1)\n"
        ),
        TypeError::UnhandledRaise(_)
    ));
    let ownership_error = err(
        "struct Token:\n    var value: Int\n    def __init__(out self, value: Int):\n        self.value = value\n    def __moveinit__(out self, deinit other: Self):\n        self.value = other.value\n\n@fieldwise_init\nstruct Collector:\n    var marker: Int\n    def take(self, var **options: Token):\n        pass\n\nvar collector = Collector(0)\nvar token = Token(1)\ncollector.take(item=token)\n",
    );
    assert!(
        matches!(
            ownership_error,
            TypeError::NonCopyable { .. }
                | TypeError::BadCall { .. }
                | TypeError::TraitNotSatisfied { .. }
        ),
        "got {ownership_error:?}"
    );
    let storage_error = err(
        "struct Token:\n    var value: Int\n    def __init__(out self, value: Int):\n        self.value = value\n    def __moveinit__(out self, deinit other: Self):\n        self.value = other.value\n\n@fieldwise_init\nstruct Collector:\n    var marker: Int\n    def take(self, var **options: Token):\n        pass\n",
    );
    assert!(
        matches!(
            &storage_error,
            TypeError::TraitNotSatisfied { trait_name, .. } if trait_name == "Copyable"
        ),
        "got {storage_error:?}"
    );
}

#[test]
fn bounded_trait_methods_share_generic_keyword_collection_and_effect_checks() {
    ok(
        "trait Collects:\n    def count[Element: Copyable & Movable](self, var **options: Element) -> Int: ...\n\ndef direct[Target: Collects](target: Target) -> Int:\n    return target.count(first=1, second=2)\n\ndef relay[Target: Collects](target: Target, var **options: Int) -> Int:\n    return target.count(**options^)\n",
    );
    assert!(matches!(
        err(
            "trait Collects:\n    def count[Element: Copyable & Movable](self, var **options: Element) -> Int: ...\n\ndef bad[Target: Collects](target: Target) -> Int:\n    return target.count(first=1, second=\"wrong\")\n"
        ),
        TypeError::BadCall { .. } | TypeError::TypeMismatch { .. }
    ));
    assert!(matches!(
        err(
            "trait FallibleCollector:\n    def collect(self, var **options: Int) raises -> Int: ...\n\ndef call[Target: FallibleCollector](target: Target) -> Int:\n    return target.collect(code=1)\n"
        ),
        TypeError::UnhandledRaise(_)
    ));
}

#[test]
fn accepts_positional_only_and_keyword_only_markers() {
    ok_std("def first(a: Int, b: Int, /) -> Int:\n    return a\n\nvar x: Int = first(1, 2)\n");
    ok_std(
        "def scale(a: Int, *, by: Int) -> Int:\n    return a * by\n\nvar x: Int = scale(4, by=5)\n",
    );
    ok_std(
        "def total(*values: Int, scale: Int) -> Int:\n    var t: Int = 0\n    for v in values:\n        t = t + v\n    return t * scale\n\nvar x: Int = total(1, 2, 3, scale=10)\n",
    );
    ok_std(
        "def needs_kw(a: Int = 1, *, b: Int) -> Int:\n    return a + b\n\nvar x: Int = needs_kw(b=4)\n",
    );

    assert!(matches!(
        err_std("def first(a: Int, /) -> Int:\n    return a\n\nvar x: Int = first(a=1)\n"),
        TypeError::BadCall { .. }
    ));
    assert!(matches!(
        err_std(
            "def scale(a: Int, *, by: Int) -> Int:\n    return a * by\n\nvar x: Int = scale(4, 5)\n"
        ),
        TypeError::ArityMismatch { .. }
    ));
    assert!(matches!(
        err_std(
            "def needs_kw(a: Int = 1, *, b: Int) -> Int:\n    return a + b\n\nvar x: Int = needs_kw()\n"
        ),
        TypeError::BadCall { .. }
    ));
}

/// A leaf naming a `ref` binding is written through, so its element is
/// judged against the referent's type; and a field of a temporary is a
/// tuple a leaf's element is read from.
#[test]
fn a_destructured_leaf_writes_through_a_ref_binding() {
    ok_std(
        "def pair() -> Tuple[Int, Int]:\n    return (7, 8)\n\n\
         def main():\n    var x = 1\n    ref r = x\n    var y = 2\n    r, y = pair()\n",
    );
    let error = check_with_std(
        "def pair() -> Tuple[String, Int]:\n    return (\"a\", 8)\n\n\
         def main():\n    var x = 1\n    ref r = x\n    var y = 2\n    r, y = pair()\n",
    )
    .expect_err("a `String` does not fit an `Int` referent");
    assert!(
        matches!(&error, TypeError::TypeMismatch { expected, .. } if expected == "Int"),
        "{error}"
    );
    ok_std(
        "struct H(Movable):\n    var p: Tuple[Int, String]\n\n\
         \x20   def __init__(out self):\n        self.p = (1, \"a\")\n\n\
         def main():\n    var a, b = H().p\n    print(a, b)\n",
    );
}

#[test]
fn a_destructured_ref_leaf_is_an_immutable_reference() {
    // A `ref` leaf of a tuple target reads its piece through an immutable
    // reference, as on the pin, whatever the source's mutability.
    ok_std(
        "def main():\n    var pr = (1, (2, 3))\n    (var q, (ref r, _)) = pr\n    print(q, r)\n",
    );
    assert!(matches!(
        err_std("def main():\n    var pr = (1, 2)\n    (var q, ref r) = pr\n    r = 9\n    print(q, r)\n"),
        TypeError::ImmutableBinding(name) if name == "r"
    ));
}

#[test]
fn accepts_variadic_args() {
    // A `*args` parameter is the bundled `VariadicList[T]` in the body; a
    // call collects extras.
    ok_std(
        "def sum(*values: Int) -> Int:\n    var t: Int = 0\n    for v in values:\n        t = t + v\n    return t\n\nvar a: Int = sum()\nvar b: Int = sum(1, 2, 3)\n",
    );
    // Regular params before the variadic.
    ok_std(
        "def tag(label: StringLiteral, *nums: Int) -> Int:\n    return len(nums)\n\nvar a: Int = tag(\"x\", 1, 2)\n",
    );
    // Each overflow argument must match the element type.
    assert!(matches!(
        err_std("def sum(*values: Int) -> Int:\n    return 0\n\nvar z: Int = sum(1, \"x\")\n"),
        TypeError::TypeMismatch { .. }
    ));
    // A required regular parameter is still enforced.
    assert!(matches!(
        err_std(
            "def tag(label: StringLiteral, *nums: Int) -> Int:\n    return 0\n\nvar z: Int = tag()\n"
        ),
        TypeError::BadCall { .. }
    ));
    ok_std("def f[T: AnyType](*a: T) -> Int:\n    return len(a)\n\nvar n: Int = f(1, 2, 3)\n");
}

#[test]
fn accepts_a_heterogeneous_variadic_type_pack() {
    ok_std(
        "def count[*ArgTypes: AnyType](*args: *ArgTypes) -> Int:\n    return len(args)\n\ndef main():\n    var n: Int = count(1, \"two\", True)\n",
    );
}

#[test]
fn accepts_string_compile_time_value_parameters() {
    ok_std(
        "@fieldwise_init\nstruct Named[label: StringLiteral]:\n    var value: Int\n\nvar item: Named[\"answer\"] = Named[\"answer\"](42)\n",
    );
}

#[test]
fn applies_defaulted_compile_time_value_parameters() {
    ok(
        "@fieldwise_init\nstruct Buffer[size: Int = 4]:\n    var value: Int\n\nvar inferred: Buffer = Buffer(1)\nvar explicit: Buffer[8] = Buffer[8](2)\n",
    );
}

#[test]
fn applies_a_slice_subscript_of_a_compile_time_value() {
    ok_std(
        "def g[c: Span[Float64, _]]():\n    print(len(c))\n\ndef main():\n    comptime c = List([Float64(1.0), 2.0, 3.0])\n    g[c[:2]]()\n",
    );
}

#[test]
fn rejects_a_slice_subscript_at_a_mismatched_span_parameter() {
    let error = err_std(
        "def g[c: Span[Int, _]]():\n    print(len(c))\n\ndef main():\n    comptime c = List([Float64(1.0), 2.0, 3.0])\n    g[c[:2]]()\n",
    );
    assert!(
        error
            .to_string()
            .contains("expected Span[Int], found Span[Float64]"),
        "{error}"
    );
}

#[test]
fn binds_named_and_defaulted_compile_time_parameters() {
    ok(
        "@fieldwise_init\nstruct Matrix[rows: Int = 2, columns: Int = 3]:\n    var value: Int\n\nvar a: Matrix[columns=4, rows=1] = Matrix[columns=4, rows=1](7)\nvar b: Matrix = Matrix(8)\n",
    );
}

#[test]
fn evaluates_defaults_that_depend_on_earlier_parameters() {
    ok(
        "@fieldwise_init\nstruct Matrix[rows: Int, columns: Int = rows + 1]:\n    var value: Int\n\nvar matrix: Matrix[3] = Matrix[3](7)\n",
    );
}

#[test]
fn applies_defaulted_type_parameters() {
    ok(
        "@fieldwise_init\nstruct Box[T: Copyable & Deinitable = Int]:\n    var value: Self.T\n\nvar box: Box = Box(7)\n",
    );
}

#[test]
fn supports_parameterized_aggregate_compile_time_values() {
    ok_std(
        "@fieldwise_init\nstruct Selection[indices: List[Int]]:\n    var value: Int\n\nvar selected: Selection[[0, 2, 4]] = Selection[[0, 2, 4]](9)\n",
    );
}

#[test]
fn rejects_explicit_infer_only_compile_time_parameters() {
    let error = err(
        "def identity[T: Copyable, //, U: AnyType](value: T) -> T:\n    return value.copy()\n\nvar value: Int = identity[Int, Int](1)\n",
    );
    // The pin: "invalid call to 'identity': unexpected parameter".
    assert!(
        matches!(&error, TypeError::BadCall { reason, .. } if reason == "unexpected parameter"),
        "got {error:?}"
    );
}

#[test]
fn binds_infer_only_parameter_by_keyword() {
    // Positional arguments bind first, to the slots that are not
    // infer-only; a keyword then binds its parameter by name, as on the pin.
    ok_std(
        "def f[T: Writable & ImplicitlyCopyable, //, n: Int](x: T) -> Int:\n    return n\n\nstruct B[d: DType, //, n: Int]:\n    def __init__(out self):\n        pass\n\nvar a: Int = f[T=Int, n=3](1)\nvar b: Int = f[T=Int, 3](1)\nvar c = B[d=DType.int8, 4]()\n",
    );
}

#[test]
fn rejects_keyword_for_a_positionally_bound_parameter() {
    // `C[a=1, 2]` binds `2` to `a` first, so the keyword finds `a` filled.
    let error = err(
        "struct C[a: Int, b: Int]:\n    def __init__(out self):\n        pass\n\nvar c = C[a=1, 2]()\n",
    );
    assert!(
        error
            .to_string()
            .contains("unexpected keyword parameter 'a'"),
        "got {error:?}"
    );
}

#[test]
fn infers_generic_static_and_instance_method_parameters() {
    ok_std(
        "@fieldwise_init\nstruct Factory:\n    var marker: Int\n    @staticmethod\n    def make[T: Copyable](value: T) -> T:\n        return value.copy()\n    def echo[T: Copyable](self, value: T) -> T:\n        return value.copy()\n\nvar factory = Factory(0)\nvar a: Int = Factory.make(1)\nvar b: String = factory.echo(\"ok\")\n",
    );
}

#[test]
fn infers_parametric_struct_static_parameters() {
    // Explicit bracket receiver and bare receiver (struct parameters
    // inferred from the argument types) both dispatch a parametric struct's
    // static; the receiver substitution resolves `Self` in the return type.
    ok_std(
        "struct Box[T: Copyable & Movable & Deinitable]:\n    var item: Self.T\n\n    def __init__(out self, var item: Self.T):\n        self.item = item^\n\n    @staticmethod\n    def filled(var item: Self.T) -> Self:\n        return Box(item^)\n\nvar a: Box[Int] = Box[Int].filled(7)\nvar b: Box[String] = Box.filled(String(\"hi\"))\n",
    );
    // A sole static candidate surfaces the receiver solver's own diagnostic
    // instead of collapsing it into a generic no-overload failure.
    assert!(matches!(
        err_std(
            "struct Box[T: Copyable & Movable & Deinitable]:\n    var item: Self.T\n\n    def __init__(out self, var item: Self.T):\n        self.item = item^\n\n    @staticmethod\n    def filled(var item: Self.T) -> Self:\n        return Box(item^)\n\nvar a = Box[Int, Int].filled(7)\n"
        ),
        TypeError::WrongTypeArgCount { .. }
    ));
}

#[test]
fn statics_through_origin_applications_partition_and_bind_origins() {
    // The origin slot partitions out of the receiver application as it does
    // for construction; a static binding `ref [Self.o]` arguments checks the
    // explicit origin against the argument that binds the slot.
    let view = "struct View[o: Origin[mut=True]]:\n    var r: Pointer[Int, Self.o]\n\n    def __init__(out self, ref [Self.o] x: Int):\n        self.r = Pointer(to=x)\n\n    @staticmethod\n    def make(ref [Self.o] x: Int) -> View[Self.o]:\n        return View[Self.o](x)\n\n    @staticmethod\n    def two() -> Int:\n        return 2\n\n";
    ok(&format!(
        "{view}var w = 4\nvar n: Int = View[origin_of(w)].two()\nvar v = View[origin_of(w)].make(w)\nvar z = 1\nvar u = View.make(z)\n"
    ));
    assert!(matches!(
        err(&format!(
            "{view}var w = 4\nvar z = 9\nvar v = View[origin_of(z)].make(w)\n"
        )),
        TypeError::TypeMismatch { .. }
    ));
    // Two statics whose parameters bind the same types: the selected one's
    // `ref` clauses alone check the explicit origin.
    let concrete = "    @staticmethod\n    def of(x: Int, p: Pointer[Int, Self.o]) -> Int:\n        return x\n\n";
    let pick = |concrete: &str| {
        format!(
            "struct Pick[o: ImmOrigin]:\n    @staticmethod\n    def of[T: Copyable](ref[Self.o] x: T, p: Pointer[Int, Self.o]) -> Int:\n        return 1\n\n{concrete}var a = 1\nvar b = 2\nvar n: Int = Pick[origin_of(b)].of(a, Pointer(to=b))\n"
        )
    };
    ok(&pick(concrete));
    assert!(matches!(err(&pick("")), TypeError::TypeMismatch { .. }));
}

#[test]
fn bounded_and_builtin_write_to_check_against_the_writer() {
    // `x.write_to(writer)` on a `Writable`-bounded parameter is the
    // requirement's call and on a scalar its declared member; an unbounded
    // parameter has no such method and the argument must be a Writer.
    ok_std(
        "struct Wrap[T: Writable & ImplicitlyCopyable & Deinitable](Writable):\n    var value: Self.T\n\n    def __init__(out self, value: Self.T):\n        self.value = value\n\n    def write_to[W: Writer](self, mut writer: W):\n        writer.write(\"Wrap(\")\n        self.value.write_to(writer)\n        Int(3).write_to(writer)\n        writer.write(\")\")\n\nvar w = Wrap(8)\n",
    );
    assert!(matches!(
        err_std("def show[T: Copyable, W: Writer](x: T, mut out: W):\n    x.write_to(out)\n"),
        TypeError::NoSuchMethod { .. }
    ));
    assert!(matches!(
        err_std("var n = 3\nInt(7).write_to(n)\n"),
        TypeError::BadCall { .. }
    ));
}

#[test]
fn writer_is_the_bundled_trait_and_a_witness_may_rename_its_payload() {
    // `Writer` declares `write_string(mut self, string: StringSpan)`; a
    // conformer naming the payload otherwise still conforms, since a call
    // through the bound binds it by position. One declaring no
    // `write_string` does not.
    ok_std(
        "struct Buf(Writer):\n    var text: String\n\n    def __init__(out self):\n        self.text = String()\n\n    def write_string(mut self, chunk: StringSpan):\n        self.text += chunk\n\ndef main():\n    var b = Buf()\n    b.write(1, \"x\")\n",
    );
    assert!(matches!(
        err_std("struct Bad(Writer):\n    var n: Int\n\ndef main():\n    pass\n"),
        TypeError::MissingTraitMethod { .. }
    ));
}

#[test]
fn keyword_through_a_bound_to_a_renamed_witness_parameter_is_unsupported() {
    // The pin binds `u.f(x=4)` by the requirement's names and passes the
    // value positionally to `S.f(self, y: Int)`; the clone path would bind
    // it by the witness's, so the call is rejected rather than misbound.
    let source = "trait T:\n    def f(self, x: Int) -> Int:\n        ...\n\nstruct S(T):\n    var n: Int\n\n    def __init__(out self, n: Int):\n        self.n = n\n\n    def f(self, y: Int) -> Int:\n        return self.n + y\n\ndef g[U: T](u: U) -> Int:\n    return u.f(";
    ok_std(&format!("{source}4)\n"));
    assert!(matches!(
        err_std(&format!("{source}x=4)\n")),
        TypeError::Unsupported(_)
    ));
}

#[test]
fn struct_parameter_bounds_may_name_a_later_user_trait() {
    ok(
        "struct Boxed[T: Show & Copyable & Deinitable]:\n    var value: Self.T\n\n    def __init__(out self, var value: Self.T):\n        self.value = value^\n\n    def shown(self) -> Int:\n        return self.value.show()\n\ntrait Show:\n    def show(self) -> Int:\n        ...\n\n@fieldwise_init\nstruct Num(Show, Copyable):\n    var n: Int\n    def show(self) -> Int:\n        return self.n\n\nvar b = Boxed(Num(4))\nvar s: Int = b.shown()\n",
    );
}

#[test]
fn checks_generic_trait_method_signatures_in_their_parameter_scope() {
    ok(
        "trait Echoer:\n    def echo[T: Copyable](self, value: T) -> T:\n        ...\n\n@fieldwise_init\nstruct Echo(Echoer):\n    var marker: Int\n    def echo[T: Copyable](self, value: T) -> T:\n        return value.copy()\n\nvar echo = Echo(0)\nvar answer: Int = echo.echo(42)\n",
    );
}

#[test]
fn enforces_trailing_where_constraints_and_type_equality() {
    ok_std(
        "def positive[n: Int]() -> Int where n > 0:\n    return n\n\ndef comparable[T: AnyType](value: T) -> Int where conforms_to(T, Comparable) and T == Int:\n    return 1\n\nvar a = positive[2]()\nvar b = comparable(3)\n",
    );
    assert!(matches!(
        err_std(
            "def positive[n: Int]() -> Int where n > 0:\n    return n\n\nvar a = positive[0]()\n"
        ),
        TypeError::BadCall { .. }
    ));
    // A string literal is `Comparable`, as at the pin.
    ok_std(
        "def comparable[T: AnyType](value: T) -> Int where conforms_to(T, Comparable):\n    return 1\n\nvar a = comparable(\"no\")\n",
    );
}

#[test]
fn refines_a_type_parameter_by_its_scope_where_facts_only() {
    let prelude =
        "trait Sh:\n    def sh(self, t: Int): ...\n\ntrait HasN:\n    comptime N: Int\n\n";
    ok_std(&format!(
        "{prelude}def run[T: Copyable](s: T) where conforms_to(T, Sh):\n    s.sh(1)\n\ndef guarded[T: Copyable](s: T):\n    comptime if conforms_to(T, Sh):\n        s.sh(1)\n\ndef member[T: Copyable](s: T) -> Int where conforms_to(T, HasN):\n    return T.N\n"
    ));
    assert!(matches!(
        err_std(&format!(
            "{prelude}def run[T: Copyable](s: T):\n    comptime if conforms_to(T, Sh):\n        pass\n    s.sh(1)\n"
        )),
        TypeError::NoSuchMethod { .. }
    ));
}

#[test]
fn gates_methods_with_parent_parameter_where_constraints() {
    ok_std(
        "@fieldwise_init\nstruct Wrapper[T: Copyable & Deinitable]:\n    var value: Self.T\n    def compare(self, other: Self.T) -> Bool where conforms_to(Self.T, Comparable):\n        return True\n\nvar wrapped = Wrapper[Int](1)\nvar same = wrapped.compare(1)\n",
    );
    assert!(matches!(
        err_std(
            "@fieldwise_init\nstruct Wrapper[T: Copyable & Deinitable]:\n    var value: Self.T\n    def compare(self, other: Self.T) -> Bool where conforms_to(Self.T, Comparable):\n        return False\n\n@fieldwise_init\nstruct Tag(Copyable):\n    var n: Int\n\nvar wrapped = Wrapper[Tag](Tag(1))\nvar same = wrapped.compare(Tag(2))\n"
        ),
        TypeError::NoSuchMethod { .. } | TypeError::BadCall { .. }
    ));
}

#[test]
fn applies_implicit_conversion_to_a_specialized_generic_target() {
    ok(
        "struct Box[T: Movable & Deinitable]:\n    var value: Self.T\n    @implicit\n    def __init__(out self, value: Self.T):\n        self.value = value\n\ndef take(value: Box[Int]) -> Int:\n    return value.value\n\nvar answer: Int = take(42)\n",
    );
}

#[test]
fn checks_each_heterogeneous_pack_element_against_its_bound() {
    let error = err_std(
        "def count[*ArgTypes: Intable](*args: *ArgTypes) -> Int:\n    return len(args)\n\ndef main():\n    var n: Int = count(1, \"two\")\n",
    );
    assert!(
        matches!(&error, TypeError::BadCall { func, reason }
            if func == "count" && reason.contains("does not conform to trait 'Intable'")),
        "{error:?}"
    );
}

#[test]
fn struct_pack_collector_checks_each_argument_against_its_element() {
    // `*b: *Self.Ts` on `V[Int, String]` takes exactly an `Int` and a
    // `String`: one short of the pack, or the two swapped, matches nothing.
    let declaration = "struct V[*Ts: Writable]:\n    def __init__(out self):\n        pass\n\n    def put(self, *b: *Self.Ts):\n        print(b.__len__())\n\n";
    ok_std(&format!(
        "{declaration}def main():\n    V[Int, String]().put(1, \"x\")\n"
    ));
    for call in ["put(1)", "put(\"a\", 1)"] {
        let error = err_std(&format!(
            "{declaration}def main():\n    V[Int, String]().{call}\n"
        ));
        assert!(
            matches!(&error, TypeError::BadCall { func, .. } if func == "put"),
            "{call}: {error:?}"
        );
    }
}

#[test]
fn struct_pack_collector_rejects_a_pack_of_other_bounds() {
    // The pin's packs are invariant in their bounds: a `Writable & Movable`
    // pack spread into `V[*Ts]`'s `Writable` collector is rejected, while a
    // `def`'s own pack is inferred from the spread.
    let error = err_std(
        "struct V[*Ts: Writable]:\n    def __init__(out self):\n        pass\n\n    def put(self, *b: *Self.Ts):\n        print(b.__len__())\n\ndef fwd[*Ts: Writable & Movable](*a: *Ts):\n    V[*Ts]().put(*a)\n\ndef main():\n    fwd(1, \"x\")\n",
    );
    assert!(
        matches!(&error, TypeError::BadCall { func, .. } if func == "put"),
        "{error:?}"
    );
    ok_std(
        "def g[*Us: Writable](*b: *Us):\n    print(b.__len__())\n\ndef fwd[*Ts: Writable & Movable](*a: *Ts):\n    g(*a)\n\ndef main():\n    fwd(1, \"x\")\n",
    );
}

#[test]
fn nightly_pack_conformance_checks_every_type_value() {
    ok_std(
        "def count[*Ts: AnyType](*args: *Ts) -> Int where conforms_to(Ts.values, Writable):\n    return len(args)\n\ndef main():\n    var n = count(1, \"two\", True)\n",
    );
    assert!(matches!(
        err_std(
            "@fieldwise_init\nstruct Opaque:\n    var n: Int\n\ndef count[*Ts: AnyType](*args: *Ts) -> Int where conforms_to(Ts.values, Writable):\n    return len(args)\n\ndef main():\n    var n = count(Opaque(1))\n"
        ),
        TypeError::BadCall { .. }
    ));
}

#[test]
fn int_is_scalar_dtype_int_and_simdlength_drives_width_values() {
    ok_std(
        "def width_value[width: SIMDLength]() -> Int where width > 0:\n    return width\n\ndef main():\n    var scalar: Scalar[DType.int] = 41\n    var same: Int = Scalar[DType.int](scalar + 1)\n    var vector: SIMD[DType.int, 4] = SIMD[DType.int, 4](1, 2, 3, 4)\n    var width = width_value[4]()\n",
    );
}

#[test]
fn removed_simdsize_alias_rejects() {
    // Upstream removed the transitional `SIMDSize` spelling (2026-08); it no
    // longer classifies a width value parameter, so the explicit `[4]` is a
    // value supplied to what is now an unknown type-parameter bound.
    assert!(
        check_source(
            "def width_value[width: SIMDSize]() -> Int where width > 0:\n    return width\n\ndef main():\n    var width = width_value[4]()\n",
        )
        .is_err()
    );
}

#[test]
fn accepts_default_argument_values() {
    // A default lets a call omit the trailing argument.
    ok_std(
        "def my_pow(base: Int, exp: Int = 2) -> Int:\n    return base ** exp\n\nvar a: Int = my_pow(3)\nvar b: Int = my_pow(3, 3)\n",
    );
}

#[test]
fn accepts_implicit_conversion_in_parameter_defaults() {
    // A default value that is not the parameter's type but converts to it
    // through an `@implicit` constructor is accepted (the same coercion the
    // binding and argument positions allow) — the upstream `arg: Optional[T] =
    // None` pattern, exercised here stdlib-free with a user `@implicit` ctor at
    // both the free-function and method default sites.
    ok_std(concat!(
        "struct Wrap(Copyable, Movable):\n",
        "    var v: Int\n",
        "    @implicit\n",
        "    def __init__(out self, marker: __mlir_type.`!kgen.none`):\n",
        "        self.v = 0\n",
        "    def __init__(out self, n: Int):\n",
        "        self.v = n\n",
        "    def scaled(self, factor: Wrap = None) -> Int:\n",
        "        return self.v + factor.v\n",
        "\n",
        "def wrapped(arg: Wrap = None) -> Int:\n",
        "    return arg.v\n",
    ));
}

#[test]
fn rejects_a_default_naming_runtime_storage() {
    // A default is evaluated at compile time, so it cannot read an enclosing
    // local; an enclosing value parameter is a compile-time binding.
    assert!(matches!(
        err("def main():\n    var x = 1\n\n    def inner(y: Int = x) -> Int:\n        return y\n\n    _ = inner()\n"),
        TypeError::DynamicDefault(name) if name == "x"
    ));
    ok(
        "def outer[n: Int]() -> Int:\n    def inner(y: Int = n) -> Int:\n        return y\n\n    return inner(1)\n",
    );
}

#[test]
fn rejects_bad_default_values_and_arity() {
    // Default value must fit the parameter type.
    assert!(matches!(
        err("def f(a: Int, b: Int = \"x\") -> Int:\n    return a\n"),
        TypeError::TypeMismatch { .. }
    ));
    // A required parameter cannot follow a defaulted one.
    assert!(matches!(
        err("def f(a: Int = 1, b: Int) -> Int:\n    return a\n"),
        TypeError::Unsupported(_)
    ));
    // Fewer than the required count leaves a required argument unbound (BadCall);
    // more than the total is a too-many-positional arity error.
    assert!(matches!(
        err("def f(a: Int, b: Int = 2) -> Int:\n    return a\n\nvar z: Int = f()\n"),
        TypeError::BadCall { .. }
    ));
    assert!(matches!(
        err("def f(a: Int, b: Int = 2) -> Int:\n    return a\n\nvar z: Int = f(1, 2, 3)\n"),
        TypeError::ArityMismatch { .. }
    ));
    ok(
        "def f[T: Copyable & Movable](a: T, b: Int = 2) -> T:\n    return a.copy()\n\nvar n: Int = f(1)\n",
    );
}

#[test]
fn generic_calls_share_ordinary_argument_binding() {
    ok(
        "def choose[T: Copyable & Movable](first: T, /, offset: Int = 0, *, use_offset: Bool = False) -> T:\n    return first.copy()\n\nvar a: Int = choose(1, offset=2, use_offset=True)\n",
    );
    assert!(matches!(
        err(
            "def f[T: Copyable & Movable](x: T, /) -> T:\n    return x.copy()\n\nvar n: Int = f(x=1)\n"
        ),
        TypeError::BadCall { .. }
    ));
}

#[test]
fn accepts_keyword_arguments_and_reports_mismatches() {
    // Keyword args to a free function type-check (any order, mixed with positional).
    ok_std(
        "def f(a: Int, b: Int) -> Int:\n    return a - b\n\nvar z: Int = f(b=1, a=2)\nvar w: Int = f(2, b=1)\n",
    );
    // Unknown keyword, an argument bound twice, or a missing required argument.
    for src in [
        "def f(a: Int) -> Int:\n    return a\n\nvar z: Int = f(x=1)\n",
        "def f(a: Int, b: Int) -> Int:\n    return a\n\nvar z: Int = f(1, a=2)\n",
        "def f(a: Int, b: Int) -> Int:\n    return a\n\nvar z: Int = f(b=2)\n",
    ] {
        assert!(
            matches!(err_std(src), TypeError::BadCall { .. }),
            "expected BadCall for: {src}"
        );
    }
    // A keyword-argument type mismatch is still a TypeMismatch.
    assert!(matches!(
        err_std("def f(a: Int) -> Int:\n    return a\n\nvar z: Int = f(a=\"x\")\n"),
        TypeError::TypeMismatch { .. }
    ));
    // Keyword args to a built-in are rejected.
    assert!(matches!(
        err_std("def main():\n    print(len(x=\"hi\"))\n"),
        TypeError::BadCall { .. }
    ));
    // Ordinary user methods use the same keyword matcher.
    ok_std(
        "@fieldwise_init\nstruct C:\n    var n: Int\n\n    def g(self, k: Int) -> Int:\n        return k\n\nvar z: Int = C(1).g(k=2)\n",
    );
}

#[test]
fn method_argument_markers_and_keywords_are_checked() {
    ok_std(
        "@fieldwise_init\nstruct C:\n    var n: Int\n    def f(self, x: Int, /, y: Int = 2, *, scale: Int = 1) -> Int:\n        return (x + y) * scale\n\nvar c: C = C(0)\nvar n: Int = c.f(1, scale=3)\n",
    );
    let error = err_std(
        "@fieldwise_init\nstruct C:\n    var n: Int\n    def f(self, x: Int, /) -> Int:\n        return x\n\nvar c: C = C(0)\nvar n: Int = c.f(x=1)\n",
    );
    assert!(matches!(error, TypeError::BadCall { .. }), "got {error:?}");
}

#[test]
fn accepts_advanced_forms_on_methods_and_traits() {
    ok(
        "@fieldwise_init\nstruct C:\n    var n: Int\n\n    def f(self, k: Int = 1):\n        pass\n\nvar c: C = C(0)\nc.f()\n",
    );
    ok("trait T:\n    def m(self, *args: Int) -> Int:\n        ...\n");
}

#[test]
fn plain_signatures_are_unaffected() {
    ok_std("def add(a: Int, b: Int) -> Int:\n    return a + b\n\nvar z: Int = add(1, 2)\n");
    // A parameter literally named after a convention word still works.
    ok_std("def g(read: Int) -> Int:\n    return read\n\nvar z: Int = g(5)\n");
}

// --- Expression syntax parsed but semantics deferred (syntax-first phase) ---

#[test]
fn unlinked_string_annotation_fails_explicitly() {
    // Without the prelude, `String` is not a declared type: the raw seam
    // rejects the annotation instead of silently diverging from the linked
    // build's nominal-String takeover. Focused tests spell `StringLiteral`.
    let error = err("var s: String = \"x\"\n");
    assert!(
        format!("{error:?}").contains("String"),
        "expected an unknown-type error naming String, got {error:?}"
    );
}

#[test]
fn expression_surface_type_checks() {
    // A t-string is a lazy TString value, not a builtin String.
    let error = err_std("var s: String = t\"x{1}\"\n");
    assert!(
        format!("{error:?}").contains("TString"),
        "expected a TString mismatch, got {error:?}"
    );
    ok_std("print(t\"x{1}\")\n");
    ok_std("var n: Int = 0\nvar one: Int = (n := 1)\nprint(n)\n");
    // Ternary, chained comparison, and slices are implemented too.
    ok_std("var m: Int = 1 if True else 2\nprint(m)\n");
    ok_std("var t: Bool = 0 < 1 < 2\nprint(t)\n");
    ok_std("var xs: List[Int] = [1, 2, 3]\nvar ys = xs[0:2]\nprint(ys)\n");
    // A contiguous List slice borrows a Span; it is not an owned List.
    let error = err_std("var xs: List[Int] = [1, 2, 3]\nvar ys: List[Int] = xs[0:2]\n");
    assert!(
        format!("{error:?}").contains("Span"),
        "expected a Span mismatch, got {error:?}"
    );
    // A lone comparison is unaffected (still type-checks).
    ok_std("var b: Bool = 1 < 2\n");
}

#[test]
fn ternary_chained_comparison_and_unpacking_type_check() {
    // Ternary branches must unify; the condition must test as a Bool.
    ok_std("def f(n: Int) -> Int:\n    return 1 if n > 0 else -1\n");
    assert!(matches!(
        err_std("var m: Int = 1 if (5, 6) else 2\n"),
        TypeError::TypeMismatch { .. }
    ));
    // Chained comparison → Bool.
    ok_std("def g(i: Int, n: Int) -> Bool:\n    return 0 <= i < n\n");
    // Tuple unpacking: arity + element types.
    ok_std(
        "var t: Tuple[Int, String] = (1, \"a\")\nvar x: Int = 0\nvar s: String = \"\"\nx, s = t\n",
    );
    assert!(matches!(
        err_std(
            "var t: Tuple[Int, Int] = (1, 2)\nvar a: Int = 0\nvar b: Int = 0\nvar c: Int = 0\na, b, c = t\n"
        ),
        TypeError::TypeMismatch { .. }
    ));
}

// --- Decorators + dunder / receiver conventions ---

#[test]
fn accepts_decorators_and_plain_dunders() {
    ok_std("@always_inline\ndef f(x: Int) -> Int:\n    return x\n\nvar z: Int = f(1)\n");
    ok_std(
        "@doc_hidden\n@stable(since=\"1.0\")\n@deprecated(\"old\")\n@fieldwise_init\nstruct P:\n    var x: Int\n\nvar p: P = P(1)\n",
    );
    // A dunder method with a plain `self` type-checks like any method.
    ok_std(
        "@fieldwise_init\nstruct V:\n    var x: Int\n\n    def __eq__(self, o: V) -> Bool:\n        return self.x == o.x\n",
    );
}

#[test]
fn decorators_unknown_at_their_site_are_rejected_as_at_the_pin() {
    let invalid = |source: &str| match err(source) {
        TypeError::InvalidDecorator(message) => message,
        other => panic!("expected an invalid decorator, found {other:?}"),
    };
    let structure = |decorator: &str| format!("{decorator}\nstruct P:\n    var x: Int\n");
    let def = |decorator: &str| format!("{decorator}\ndef f(x: Int) -> Int:\n    return x\n");
    assert_eq!(
        invalid(&structure("@value")),
        "use of unknown declaration 'value'"
    );
    assert_eq!(
        invalid(&structure("@always_inline")),
        "use of unknown declaration 'always_inline'"
    );
    assert_eq!(
        invalid(&structure("@register_passable")),
        "decorator @register_passable is removed, conform to RegisterPassable trait instead"
    );
    assert_eq!(invalid(&def("@frob")), "use of unknown declaration 'frob'");
    assert_eq!(
        invalid(&def("@fieldwise_init")),
        "use of unknown declaration 'fieldwise_init'"
    );
    assert_eq!(
        invalid(&def("@staticmethod")),
        "only methods on structs may be declared static"
    );
    assert_eq!(
        invalid(&def("@deprecated")),
        "@deprecated requires a reason message or a replacement symbol (with 'use')"
    );
}

#[test]
fn inline_decorator_operands_match_the_pin() {
    let invalid = |source: &str| match err(source) {
        TypeError::InvalidDecorator(message) => message,
        other => panic!("expected an invalid decorator, found {other:?}"),
    };
    let def = |decorator: &str| format!("{decorator}\ndef f(x: Int) -> Int:\n    return x\n");
    ok(&def("@inline(.always)"));
    ok(&def("@inline(InlineLevel.never)"));
    ok(&def("@inline(.nodebug)\n@always_inline(\"nodebug\")"));
    assert_eq!(
        invalid(&def("@inline")),
        "'@inline' decorator takes exactly 1 argument, found 0"
    );
    assert_eq!(
        invalid(&def("@inline(.always, level=.never)")),
        "'@inline' decorator takes exactly 1 argument, found 2"
    );
    assert_eq!(
        invalid(&def("@inline(level=.always)")),
        "'@inline' argument must be positional"
    );
    assert_eq!(
        invalid(&def("@inline(.builtin)")),
        "'InlineLevel' value has no attribute 'builtin'"
    );
    assert_eq!(
        invalid(&def("@inline(.always)\n@inline(.never)")),
        "function has conflicting inline level from a previous '@inline' decorator"
    );
    assert!(matches!(err(&def("@inline(1)")), TypeError::Unsupported(_)));
}

#[test]
fn builtin_body_rules_match_the_pin() {
    let rejected = |body: &str| match err_std(&format!(
        "@always_inline(\"builtin\")\ndef f(n: Int) -> Int:\n{body}\n"
    )) {
        TypeError::InvalidDecorator(message) => message,
        other => panic!("expected a builtin body rejection, found {other:?}"),
    };
    let reason = |reason: &str| format!("'@always_inline(\"builtin\")' {reason}");
    let calls = reason("only supports calls to other '@always_inline(\"builtin\")' functions");
    assert_eq!(
        rejected("    if n > 3:\n        return 1\n    return n"),
        reason("does not support MLIR operation lit.return")
    );
    assert_eq!(
        rejected("    var m = n\n    if m > 3:\n        m = 3\n    return m"),
        reason("can only handle single-result if")
    );
    assert_eq!(
        rejected("    var m = n\n    while m > 3:\n        m -= 1\n    return m"),
        reason("does not support MLIR operation lit.loop")
    );
    assert_eq!(
        rejected("    var m = n\n    m += 2\n    return m"),
        reason("could not resolve operand value")
    );
    assert_eq!(rejected("    return n // 2"), calls);
    assert_eq!(rejected("    return n % 2"), calls);
    assert_eq!(
        err_std(
            "def g(n: Int) -> Int:\n    return n\n@always_inline(\"builtin\")\ndef f(n: Int) -> Int:\n    return g(n)\n"
        ),
        TypeError::InvalidDecorator(calls)
    );
    assert_eq!(
        err_std("@always_inline(\"builtin\")\ndef f(n: Int) raises -> Int:\n    return n\n"),
        TypeError::InvalidDecorator(reason("does not support this argument convention"))
    );
    // A folded body is its expression, so the call and the spelled
    // arithmetic are one type; an undecorated callee stays an application.
    let signature = |decorator: &str| {
        format!(
            "{decorator}\ndef twice(n: Int) -> Int:\n    var m = n + 1\n    return m + n - 1\n\
             def f[n: Int](x: SIMD[DType.int8, twice(n)]) -> SIMD[DType.int8, n + n]:\n    return x\n"
        )
    };
    ok_std(&signature("@always_inline(\"builtin\")"));
    assert!(matches!(
        err_std(&signature("@always_inline")),
        TypeError::TypeMismatch { .. }
    ));
}

#[test]
fn trait_method_inline_decorators_match_the_pin() {
    let trait_method = |decorator: &str, body: &str| {
        format!("trait Tr:\n    {decorator}\n    def m(self) -> Int:\n        {body}\n")
    };
    ok(&trait_method("@always_inline", "return 1"));
    ok(&trait_method("@always_inline(\"nodebug\")", "..."));
    let invalid = |source: &str| match err(source) {
        TypeError::InvalidDecorator(message) => message,
        other => panic!("expected an invalid decorator, found {other:?}"),
    };
    assert_eq!(
        invalid(&trait_method("@always_inline(\"bogus\")", "return 1")),
        "'@always_inline' operand must be \"nodebug\" or \"builtin\""
    );
    assert_eq!(
        invalid(&trait_method("@always_inline\n    @no_inline", "...")),
        "function has conflicting inline level from a previous '@no_inline' decorator"
    );
    ok(&trait_method("@doc_hidden", "..."));
    ok(&trait_method("@stable(since=\"1.0\")", "..."));
    assert_eq!(
        invalid(&trait_method("@frob", "...")),
        "use of unknown declaration 'frob'"
    );
}

#[test]
fn flags_out_self_and_accepts_static_methods() {
    // `out self` on a non-__init__ method is still unsupported (only `__init__`
    // may initialize the receiver).
    assert!(matches!(
        err("struct W:\n    var x: Int\n\n    def reset(out self):\n        self.x = 0\n"),
        TypeError::Unsupported(_)
    ));
    ok(
        "struct S:\n    @staticmethod\n    def make(x: Int) -> Int:\n        return x\n\ndef main():\n    print(S.make(2))\n",
    );
}

#[test]
fn hand_written_init_out_self() {
    // `def __init__(out self, …)` constructs a struct without `@fieldwise_init`.
    ok(
        "struct P:\n    var x: Int\n    var y: Int\n    def __init__(out self, x: Int, y: Int):\n        self.x = x\n        self.y = y\n\ndef main():\n    var p: P = P(1, 2)\n    print(p.x)\n",
    );
    // A struct cannot have both `@fieldwise_init` and a hand-written `__init__`.
    assert!(matches!(
        err(
            "@fieldwise_init\nstruct W:\n    var x: Int\n    def __init__(out self, x: Int):\n        self.x = x\n"
        ),
        TypeError::ConflictingConstructor(_)
    ));
    // Neither a constructor nor `@fieldwise_init` → no constructor.
    assert!(matches!(
        err(
            "struct P:\n    var x: Int\n    def get(self) -> Int:\n        return self.x\n\ndef main():\n    var p: P = P(1)\n"
        ),
        TypeError::NoConstructor(_)
    ));
}

#[test]
fn handwritten_constructor_uses_default_and_keyword_binding() {
    ok(
        "struct Box:\n    var value: Int\n    def __init__(out self, value: Int = 3):\n        self.value = value\n\ndef main():\n    var a = Box()\n    var b = Box(value=7)\n    print(a.value, b.value)\n",
    );
}

#[test]
fn an_initializer_may_set_its_fields_on_each_path() {
    ok_std(
        "struct Choice:\n    var value: Int\n    def __init__(out self, choose: Bool):\n        if choose:\n            self.value = 1\n        else:\n            self.value = 2\n",
    );
    ok_std(
        "struct Choice:\n    var value: Int\n    def __init__(out self, choose: Bool) raises:\n        if choose:\n            self.value = 1\n        else:\n            raise \"no value\"\n",
    );
}

#[test]
fn trait_refinement_inherits_requirements_and_capabilities() {
    ok_std(
        "trait Named:\n    def name(self) -> String: ...\n\ntrait Described(Named):\n    def description(self) -> String: ...\n\n@fieldwise_init\nstruct Item(Described):\n    var label: String\n    def name(self) -> String:\n        return self.label\n    def description(self) -> String:\n        return self.label\n\ndef require_named[T: Named](value: T) -> String:\n    return value.name()\n\ndef main():\n    var item = Item(\"x\")\n    print(require_named(item))\n",
    );
    assert!(matches!(
        err_std(
            "trait Named:\n    def name(self) -> String: ...\n\ntrait Described(Named):\n    def description(self) -> String: ...\n\n@fieldwise_init\nstruct Bad(Described):\n    var label: String\n    def description(self) -> String:\n        return self.label\n"
        ),
        TypeError::MissingTraitMethod { method, .. } if method == "name"
    ));
}

#[test]
fn checks_callable_parameters_and_indirect_invocation() {
    ok_std(
        "def increment(x: Int) -> Int:\n    return x + 1\n\ndef apply(cb: def(Int) thin -> Int, x: Int) -> Int:\n    return cb(x)\n\ndef main():\n    var callback: def(Int) thin -> Int = increment\n    print(apply(callback, 41))\n",
    );
    assert!(matches!(
        err_std(
            "def wrong(x: StringLiteral) -> Int:\n    return 0\n\ndef apply(cb: def(Int) thin -> Int, x: Int) -> Int:\n    return cb(x)\n\ndef main():\n    print(apply(wrong, 41))\n"
        ),
        TypeError::BadCall { func, .. } if func == "apply"
    ));
}

#[test]
fn callable_type_bounds_are_dependent_nominal_and_directional() {
    ok_std(
        "def apply[T: Copyable & Deinitable, F: def(T) -> T](callback: F, value: T) -> T:\n    return callback(value)\n\ndef increment(value: Int) -> Int:\n    return value + 1\n\ndef main():\n    print(apply(increment, 41))\n",
    );
    ok_std(
        "@fieldwise_init\nstruct Add(def(Int) -> Int):\n    var delta: Int\n    def __call__(self, value: Int) -> Int:\n        return value + self.delta\n\ndef apply[F: def(Int) -> Int](callback: F, value: Int) -> Int:\n    return callback(value)\n\ndef main():\n    print(apply(Add(1), 41))\n",
    );
    // A read-only implementation demands less access than the mutable bound
    // promises to provide, and a non-raising implementation satisfies a raising
    // bound.
    ok_std(
        "def inspect(value: Int):\n    pass\n\ndef apply[F: def(mut Int) raises -> None](callback: F, mut value: Int) raises:\n    callback(value)\n\ndef main() raises:\n    var value = 1\n    apply(inspect, value)\n",
    );
}

#[test]
fn generic_anonymous_callable_bounds_are_alpha_equivalent_and_invokable() {
    ok(
        "def identity[U: ImplicitlyCopyable & Deinitable](value: U) -> U:\n    return value\n\ndef apply[F: def[T: ImplicitlyCopyable & Deinitable](T) -> T](callback: F) -> Int:\n    return callback(42)\n\ndef main():\n    print(apply(identity))\n",
    );
}

#[test]
fn callable_contract_binders_belong_to_their_own_contract() {
    // `probe`'s contract, declared first, spells its binder `wq`; `run`'s
    // binder `k` keeps its own identity, so `h[4]` binds `k`.
    ok_std(
        "def probe[func: def[wq: Int](SIMD[DType.int32, wq]) -> SIMD[DType.int32, wq]]() -> Int:\n    return 0\n\ndef run[h: def[k: Int](SIMD[DType.int32, k]) thin -> None]():\n    h[4](SIMD[DType.int32, 4](1))\n\ndef show[n: Int](v: SIMD[DType.int32, n]) -> None:\n    print(v)\n\ndef main():\n    run[show]()\n",
    );
}

#[test]
fn an_inline_parametric_function_type_scopes_its_own_binders() {
    // A function type's own `def[...]` list scopes its signature wherever
    // the type is spelled, a type argument included.
    ok_std(
        "def main():\n    var o: OptionalReg[def[d: DType, w: SIMDLength, //](SIMD[d, w]) thin -> SIMD[d, w]] = None\n    print(Bool(o))\n",
    );
    // It scopes only its own spelling: a sibling argument does not see it.
    let error = err_std(
        "struct P[F: AnyType, G: AnyType]:\n    pass\n\ndef main():\n    comptime X = P[def[d: DType](Scalar[d]) thin -> Scalar[d], Scalar[d]]\n",
    );
    assert!(error.to_string().contains("'d'"), "{error}");
}

#[test]
fn a_generator_yields_a_function_whatever_names_its_arguments() {
    let program = |function: &str| {
        format!(
            "{function}\n    return 1\n\ncomptime Always[k: Int] = f\n\ndef take[G: __generator_type[k: Int] def(Int) thin -> Int]():\n    pass\n\ndef main():\n    take[Always]()\n"
        )
    };
    for function in [
        "def f(x: Int) -> Int:",
        "def f(x: Int, /) -> Int:",
        "def f(x: Int = 3) -> Int:",
    ] {
        ok_std(&program(function));
    }
    // An argument passed by keyword alone, or by reference, is another
    // contract.
    for function in ["def f(*, x: Int) -> Int:", "def f(mut x: Int) -> Int:"] {
        let error = err_std(&program(function));
        assert!(
            matches!(&error, TypeError::ParamValueType { param, .. } if param == "G"),
            "{function}: {error}"
        );
    }
}

#[test]
fn a_generator_types_own_list_scopes_its_result() {
    ok_std(
        "def count[G: __generator_type[T: Copyable] List[T]]() -> Int:\n    return 0\n\ndef main():\n    pass\n",
    );
    let error = err_std(
        "def count[G: __generator_type[T: Copyable] List[U]]() -> Int:\n    return 0\n\ndef main():\n    pass\n",
    );
    assert!(error.to_string().contains('U'), "{error}");
}

#[test]
fn callable_contract_closes_over_receiver_parameters() {
    // `h`'s contract names `Self.dtype`, so at `C[DType.int32]` it is
    // `def(Int32)`: `show` matches it, and an `Int64` handler does not.
    let source = |handler: &str| {
        format!(
            "struct C[dtype: DType]:\n    def __init__(out self):\n        pass\n\n    def run[h: def(Scalar[Self.dtype]) thin -> None](self):\n        h(Scalar[Self.dtype](3))\n\ndef show(v: Scalar[DType.{handler}]):\n    print(v)\n\ndef main():\n    C[DType.int32]().run[show]()\n"
        )
    };
    ok_std(&source("int32"));
    let error = err_std(&source("int64"));
    assert!(
        matches!(&error, TypeError::BadCall { func, .. } if func == "run"),
        "got {error:?}"
    );
}

#[test]
fn callable_type_bound_closes_over_the_calls_value_arguments() {
    // `F`'s bound names `d`, so at an `Int32` vector it is the `int32`
    // contract: an `int32` `add` satisfies it, and a `float32` one does not.
    let source = |dtype: &str| {
        format!(
            "def add[width: SIMDLength](a: SIMD[DType.{dtype}, width], b: SIMD[DType.{dtype}, width]) -> SIMD[DType.{dtype}, width]:\n    return a + b\n\ndef red[d: DType, F: ImplicitlyCopyable & RegisterPassable & def[width: SIMDLength](SIMD[d, width], SIMD[d, width]) -> SIMD[d, width], //](x: SIMD[d, 4], func: F) -> SIMD[d, 4]:\n    return func(x, x)\n\ndef main():\n    print(red(SIMD[DType.int32, 4](1, 2, 3, 4), add))\n"
        )
    };
    ok_std(&source("int32"));
    let error = err_std(&source("float32"));
    assert!(
        matches!(&error, TypeError::TraitNotSatisfied { reason: Some(reason), .. } if reason.contains("is incompatible")),
        "got {error:?}"
    );
}

#[test]
fn generic_anonymous_callable_contracts_preserve_binder_shape_and_bounds() {
    let wrong_bounds = err(
        "def identity[U: ImplicitlyCopyable](value: U) -> U:\n    return value\n\ndef apply[F: def[T: ImplicitlyCopyable & Deinitable](T) -> T](callback: F) -> Int:\n    return callback(42)\n\ndef main():\n    print(apply(identity))\n",
    );
    assert!(matches!(wrong_bounds, TypeError::TraitNotSatisfied { .. }));

    let wrong_arity = err(
        "def first[U: ImplicitlyCopyable & Deinitable](left: U, right: U) -> U:\n    return left\n\ndef apply[F: def[T: ImplicitlyCopyable & Deinitable](T) -> T](callback: F) -> Int:\n    return callback(42)\n\ndef main():\n    print(apply(first))\n",
    );
    assert!(matches!(wrong_arity, TypeError::TraitNotSatisfied { .. }));
}

#[test]
fn rejects_parametric_function_types_as_runtime_parameter_annotations() {
    let error =
        err("def consume(callback: def[T: ImplicitlyCopyable & Deinitable](T) -> T):\n    pass\n");
    assert!(matches!(
        error,
        TypeError::Unsupported(ref feature)
            if feature.contains("runtime parameter cannot use a parametric function type")
    ));
}

#[test]
fn accepts_origin_only_parametric_function_types_as_runtime_parameter_annotations() {
    ok_std(
        "def first[o: ImmOrigin](p: Pointer[Int, o]) -> Int:\n    return p[]\n\ndef apply(f: def[o: ImmOrigin](Pointer[Int, o]) thin -> Int, x: Int) -> Int:\n    return f(Pointer(to=x))\n\ndef main():\n    print(apply(first, 3))\n",
    );
}

#[test]
fn callable_type_bounds_reject_structural_generic_overloaded_and_stronger_effects() {
    let structural = err_std(
        "@fieldwise_init\nstruct Structural:\n    def __call__(self, value: Int) -> Int:\n        return value\n\ndef apply[F: def(Int) -> Int](callback: F) -> Int:\n    return callback(1)\n\ndef main():\n    print(apply(Structural()))\n",
    );
    assert!(
        matches!(&structural, TypeError::BadCall { reason, .. }
            if reason.contains("does not conform to trait 'def(Int) -> Int'")),
        "{structural}"
    );

    let raising = err_std(
        "def fail(value: Int) raises -> Int:\n    raise Error(\"failure\")\n\ndef apply[F: def(Int) -> Int](callback: F) -> Int:\n    return callback(1)\n\ndef main():\n    print(apply(fail))\n",
    );
    assert!(matches!(raising, TypeError::TraitNotSatisfied { .. }));

    let mutable = err_std(
        "def change(mut value: Int):\n    value += 1\n\ndef apply[F: def(Int) -> None](callback: F, value: Int):\n    callback(value)\n\ndef main():\n    apply(change, 1)\n",
    );
    assert!(matches!(mutable, TypeError::TraitNotSatisfied { .. }));

    let generic = err_std(
        "def identity[T: Copyable & Deinitable](value: T) -> T:\n    return value.copy()\n\ndef apply[F: def(Int) -> Int](callback: F) -> Int:\n    return callback(1)\n\ndef main():\n    print(apply(identity))\n",
    );
    assert!(matches!(generic, TypeError::TraitNotSatisfied { .. }));

    let overloaded = err_std(
        "def choose(value: Int) -> Int:\n    return value\n\ndef choose(value: StringLiteral) -> Int:\n    return 0\n\ndef apply[F: def(Int) -> Int](callback: F) -> Int:\n    return callback(1)\n\ndef main():\n    print(apply(choose))\n",
    );
    let overloaded = overloaded.to_string();
    assert!(
        overloaded.contains("cannot form a reference to overloaded declaration of 'choose'"),
        "{overloaded}"
    );
}

#[test]
fn rejects_contextual_generic_callable_specialization() {
    // Current Mojo does not infer a generic specialization from a local
    // callable annotation: the unbound generator does not convert to it.
    assert!(matches!(
        err(
            "def identity[T: Copyable & Movable](value: T) -> T:\n    return value.copy()\n\ndef main():\n    var callback: def(Int) thin -> Int = identity\n    print(callback(42))\n"
        ),
        TypeError::GeneratorConversion { .. }
    ));
}

#[test]
fn explicitly_specializes_callable_origin_values() {
    let declaration = "def borrow[origin: Origin[mut=True]](ref[origin] value: Int) -> ref[origin] Int:\n    return value\n\n";
    ok_std(&format!(
        "{declaration}def main():\n    var value = 40\n    var function = borrow[origin_of(value)]\n    ref result = function(value)\n    result += 2\n"
    ));

    let error = err_std(&format!(
        "{declaration}def main():\n    var value = 40\n    var other = 2\n    var function = borrow[origin_of(value)]\n    ref result = function(other)\n"
    ));
    assert!(
        matches!(error, TypeError::BadCall { ref reason, .. }
            if reason.contains("doesn't match expected origin 'origin_of(value)'")),
        "got {error:?}"
    );
}

#[test]
fn a_bracket_over_a_function_binds_its_parameters() {
    // A subscript is classified by what its base denotes: over a generic
    // `def` its operands bind the parameters, positional or by keyword,
    // and the value is the instance's function type.
    let declarations = "def twice[n: Int]() -> Int:\n    return n * 2\n\ndef pair[a: Int, b: Int]() -> Int:\n    return a + b\n\ndef inc(x: Int) -> Int:\n    return x + 1\n\n";
    ok_std(&format!(
        "{declarations}def main():\n    var f: def() thin -> Int = twice[4]\n    var g = pair[a=3, b=4]\n    var h = pair[1, 2]\n    print(f() + g() + h())\n"
    ));
    let error = err_std(&format!(
        "{declarations}def main():\n    var f: def() thin -> Bool = twice[4]\n"
    ));
    assert!(
        matches!(error, TypeError::TypeMismatch { .. }),
        "got {error:?}"
    );
    // A non-generic function binds no parameter.
    let error = err_std(&format!("{declarations}def main():\n    var f = inc[0]\n"));
    assert!(
        matches!(
            error,
            TypeError::WrongTypeArgCount {
                expected: 0,
                got: 1,
                ..
            }
        ),
        "got {error:?}"
    );
}

#[test]
fn explicitly_specializes_nested_callable_origin_values() {
    ok_std(include_str!(
        "../conformance/fixtures/nested_origin_specialized_function_value.mojo"
    ));

    // The pinned compiler rejects materializing an Origin specialization of a
    // nested function that has a capture environment.
    let TypeError::Unsupported(message) = err_std(
        "def main():\n    var marker = 2\n    var value = 40\n    def borrow[origin: Origin[mut=True]](ref[origin] item: Int) {imm marker} -> ref[origin] Int:\n        print(marker)\n        return item\n    var function = borrow[origin_of(value)]\n    ref result = function(value)\n    result += marker\n",
    ) else {
        panic!("expected an unsupported-feature error");
    };
    assert!(
        message.contains("capture environment"),
        "unexpected diagnostic: {message}"
    );
}

#[test]
fn explicit_origins_participate_in_overload_and_generic_candidate_selection() {
    ok_std(
        "def choose[origin: Origin[mut=True]](ref[origin] value: Int) -> ref[origin] Int:\n    return value\n\ndef choose[origin: Origin[mut=True]](ref[origin] value: Float64) -> ref[origin] Float64:\n    return value\n\ndef main():\n    var value = 40\n    ref selected = choose[origin_of(value)](value)\n    selected += 2\n",
    );
    ok_std(
        "def borrow[T: Copyable & Deinitable, origin: Origin[mut=True]](ref[origin] value: T) -> ref[origin] T:\n    return value\n\ndef main():\n    var value = 40\n    var function = borrow[Int, origin_of(value)]\n    ref selected = function(value)\n    selected += 2\n",
    );
    ok_std(
        "def borrow[T: Copyable & Deinitable, origin: Origin[mut=True]](ref[origin] value: T) -> ref[origin] T:\n    return value\n\ndef main():\n    var value = 40\n    ref selected = borrow[origin=origin_of(value)](value)\n    selected += 2\n",
    );
}

#[test]
fn struct_application_binds_erased_origin_parameters_by_keyword() {
    let declaration = "struct W[mut: Bool, //, o: Origin[mut=mut]]:\n    var n: Int\n\n    def __init__(out self, n: Int):\n        self.n = n\n\n";
    ok_std(&format!(
        "{declaration}def main():\n    var x = 3\n    var w = W[mut=True, origin_of(x)](5)\n"
    ));
    let error = err_std(&format!(
        "{declaration}def main():\n    var x = 3\n    var w = W[mut=3, origin_of(x)](5)\n"
    ));
    assert!(
        matches!(&error, TypeError::TypeMismatch { context, .. } if context.contains("'mut'")),
        "got {error:?}"
    );
}

#[test]
fn explicit_origin_argument_binds_the_result_type_origin_slots() {
    // `slots[s.origin]` binds `o` inside the result's
    // `Pointer[Span[Int, o], ...]`, so the pointee is a span at the interior
    // origin of `xs` and a span of any other list is not. The lists are read parameters, so the
    // pointer and the span written through it do not alias.
    let declarations = "from std.memory.alloc import unsafe_alloc\n\ndef slots[o: ImmOrigin](n: Int) -> Pointer[Span[Int, o], MutUntrackedOrigin]:\n    return unsafe_alloc[Span[Int, o]](n)\n\n";
    ok_std(&format!(
        "{declarations}def run(xs: List[Int]):\n    var s = Span(xs)\n    var r = slots[s.origin](1)\n    r.unsafe_write(s)\n    r.unsafe_free()\n\ndef main():\n    run([4, 5, 6])\n"
    ));
    let error = err_std(&format!(
        "{declarations}def run(xs: List[Int], ys: List[Int]):\n    var s = Span(xs)\n    var r = slots[s.origin](1)\n    r.unsafe_write(Span(ys))\n    r.unsafe_free()\n\ndef main():\n    run([4, 5, 6], [7])\n"
    ));
    assert!(
        matches!(&error, TypeError::BadCall { func, reason } if func == "unsafe_write"
            && reason.contains("no overload matches")),
        "got {error:?}"
    );
}

#[test]
fn contextual_type_selects_an_origin_specialized_overload_value() {
    let declarations = "def choose[origin: Origin[mut=True]](ref[origin] value: Int) -> ref[origin] Int:\n    return value\n\ndef choose[origin: Origin[mut=True]](ref[origin] value: Float64) -> ref[origin] Float64:\n    return value\n\n";
    ok_std(&format!(
        "{declarations}def main():\n    var value = 40\n    var function: def(ref[origin_of(value)] Int) thin -> ref[origin_of(value)] Int = choose[origin_of(value)]\n    ref selected = function(value)\n    selected += 2\n"
    ));

    let error = err_std(&format!(
        "{declarations}def main():\n    var value = 40\n    var function = choose[origin_of(value)]\n"
    ));
    assert!(
        matches!(error, TypeError::OverloadedReference(ref name) if name == "choose"),
        "got {error:?}"
    );
}

#[test]
fn contextually_selects_an_overloaded_callable_value() {
    ok_std(
        "def choose(value: Int) -> Int:\n    return value + 1\n\ndef choose(value: StringLiteral) -> Int:\n    return 0\n\ndef main():\n    var callback: def(Int) thin -> Int = choose\n    var result: Int = callback(41)\n",
    );
    // Assignment selects as the declaration does: an overload set of thin
    // functions holds no closure.
    ok_std(
        "def choose(value: Int) -> Int:\n    return value + 1\n\ndef choose(value: StringLiteral) -> Int:\n    return 0\n\ndef main():\n    var callback: def(Int) thin -> Int\n    callback = choose\n    var result: Int = callback(41)\n",
    );
    let error = err_std(
        "def choose(value: Int) -> Int:\n    return value + 1\n\ndef choose(value: StringLiteral) -> Int:\n    return 0\n\ndef main():\n    var callback: def(Float64) thin -> Int\n    callback = choose\n",
    );
    assert!(
        matches!(error, TypeError::NoOverloadOfType { ref name, .. } if name == "choose"),
        "got {error:?}"
    );
}

#[test]
fn rejects_a_tstring_without_the_bundled_module() {
    // A raw parse links no prelude, so the entry point a t-string calls,
    // found by module path, is absent: the check says so explicitly. (No
    // `print`, which would link the prelude.)
    let error = err("def main():\n    var value: Int = 42\n    var s = t\"answer={value}\"\n");
    assert!(
        matches!(error, TypeError::Unsupported(ref message)
            if message.contains("needs the bundled 'std.format.tstring' module")),
        "got {error:?}"
    );
}

#[test]
fn accepts_numeric_bases_and_string_forms_and_tstrings() {
    // Based integers, digit separators, and single/triple-quoted strings are fully
    // supported (they are ordinary Int/String values).
    ok_std(
        "var a: Int = 0xFF\nvar b: Int = 1_000_000\nvar c: String = 'single'\nvar d: String = \"\"\"triple\"\"\"\n",
    );
    // A t-string types as the lazy TString; explicit `String(...)`
    // materializes it into the builtin string.
    ok_std("var y: Int = 1\nvar s: String = String(t\"x={y}\")\n");
    let error = err_std("var y: Int = 1\nvar s: String = t\"x={y}\"\n");
    assert!(
        format!("{error:?}").contains("TString"),
        "expected a TString mismatch, got {error:?}"
    );
}

#[test]
fn owned_self_and_owned_params_are_accepted() {
    // `deinit self` and `var`/`imm` parameter
    // conventions bind by value and now type-check (their ownership meaning is
    // handled by the ownership analysis / ASAP drops).
    assert!(
        check_with_std("@fieldwise_init\nstruct R:\n    var x: Int\n    def __deinit__(deinit self):\n        print(self.x)\n").is_ok()
    );
    assert!(check_with_std("def f(var a: Int, imm b: Int) -> Int:\n    return a + b\n").is_ok());
}

#[test]
fn nightly_implicit_deletion_controls_linearity_independently_of_the_decorator() {
    // The decorator only customizes a diagnostic. Where the conditional
    // conformance holds, the ordinary ASAP destruction path remains available.
    ok(
        "@explicit_destroy(\"unused diagnostic\")\n@fieldwise_init\nstruct Ordinary[T: Movable](Deinitable where conforms_to(T, Deinitable)):\n    var id: Int\n\ndef main():\n    var value = Ordinary[Int](1)\n",
    );
    // The decorator needs a conditional `Deinitable` conformance.
    assert!(matches!(
        err("@explicit_destroy(\"unused diagnostic\")\n@fieldwise_init\nstruct Ordinary:\n    var id: Int\n"),
        TypeError::InvalidDecorator(message)
            if message == "@explicit_destroy is not valid on `struct` with unconditional conformance to `Deinitable`"
    ));
}

#[test]
fn explicit_destroy_requires_a_diagnostic_message() {
    assert!(matches!(
        err("@explicit_destroy\nstruct Resource(Deinitable where False):\n    pass\n"),
        TypeError::InvalidDecorator(message)
            if message == "@explicit_destroy requires an argument: `@explicit_destroy(\"...\")`"
    ));
}

#[test]
fn named_out_result_mut_self_and_parametric_ref_self_are_checked() {
    // A named `out` result is caller-transparent. `mut self` is writable;
    // bare `ref self` propagates caller mutability but cannot assume it while
    // checking the unspecialized method body.
    assert!(check_source("def f(out a: Int):\n    a = 1\n").is_ok());
    assert!(
        check_source(
            "@fieldwise_init\nstruct R:\n    var x: Int\n    def m(mut self):\n        self.x = 2\n    def get(ref self) -> Int:\n        return self.x\n"
        )
        .is_ok()
    );
    assert!(matches!(
        check_source(
            "@fieldwise_init\nstruct R:\n    var x: Int\n    def m(ref self):\n        self.x = 2\n"
        ),
        Err(TypeError::ImmutableSelf)
    ));
}

#[test]
fn validates_named_origins_and_parametric_mutability() {
    assert!(
        check_with_std(
            "def observe[is_mutable: Bool, //, origin: Origin[mut=is_mutable]](ref[origin] value: Int):\n    print(value)\n"
        )
        .is_ok()
    );
    assert!(matches!(
        check_with_std("def bad(ref[missing] value: Int):\n    pass\n"),
        Err(TypeError::UndefinedVariable(name)) if name == "missing"
    ));
    assert!(
        check_with_std(
            "def pair[origin: Origin[mut=False]](ref[origin] left: Int, ref[origin] right: Int):\n    print(left + right)\n"
        )
        .is_ok()
    );
    assert!(matches!(
        check_with_std(
            "def bad[origin: Origin[mut=False]](ref[origin] value: Int):\n    value = 2\n"
        ),
        Err(TypeError::ImmutableBinding(name)) if name == "value"
    ));
}

#[test]
fn checks_reference_returns_substitution_and_escapes() {
    assert!(check_with_std(
        "def borrow[origin: Origin[mut=False]](ref[origin] value: Int) -> ref[origin] Int:\n    return value\n"
    )
    .is_ok());
    assert!(check_with_std(
        "def choose(ref left: Int, ref right: Int, flag: Bool) -> ref[left, right] Int:\n    if flag:\n        return left\n    else:\n        return right\n"
    )
    .is_ok());
    assert!(matches!(
        check_with_std(
            "def bad(ref source: Int) -> ref[source] Int:\n    var local = 1\n    return local\n"
        ),
        Err(TypeError::ReturnsReferenceToLocal)
    ));
    assert!(check_with_std(
        "def pair[origin: Origin[mut=False]](ref[origin] left: Int, ref[origin] right: Int):\n    print(left + right)\n\ndef main():\n    var value = 1\n    pair(value, value)\n"
    )
    .is_ok());
}

#[test]
fn returned_reference_origin_must_be_the_declared_one() {
    // A returned place converts to its declared origin when it is that
    // origin or a field of it, as the pin's `OriginType::covers` walks field
    // projections; a list element's interior is a different origin from the
    // list and from its holder.
    let slot = "struct Slot:\n    var item: Int\n    var items: List[Int]\n    def __init__(out self):\n        self.item = 1\n        self.items = [1]\n";
    for (signature, body) in [
        (
            "peek(ref self) -> ref[origin_of(self.item)] Int",
            "self.item",
        ),
        ("peek(ref self) -> ref[origin_of(self)] Int", "self.item"),
        (
            "at(ref self, i: Int) -> ref[origin_of(self.items)._get_owned_interior[\"element\"]] Int",
            "self.items[i]",
        ),
        ("whole(ref self) -> ref[origin_of(self)] Self", "self"),
    ] {
        assert!(
            check_with_std(&format!(
                "{slot}    def {signature}:\n        return {body}\n"
            ))
            .is_ok(),
            "{signature}"
        );
    }
    assert!(
        check_with_std(&format!(
            "{slot}def pick[o: Origin](ref[o] s: Slot) -> ref[o] Int:\n    return s.item\n"
        ))
        .is_ok()
    );
    for (signature, body) in [
        (
            "at(ref self, i: Int) -> ref[origin_of(self.items)] Int",
            "self.items[i]",
        ),
        (
            "at(ref self, i: Int) -> ref[origin_of(self)] Int",
            "self.items[i]",
        ),
    ] {
        assert!(
            matches!(
                check_with_std(&format!(
                    "{slot}    def {signature}:\n        return {body}\n"
                )),
                Err(TypeError::ReturnOriginIncompatible)
            ),
            "{signature}"
        );
    }
}

#[test]
fn immutable_returned_reference_cannot_escalate_to_mutable() {
    let error = check_source(
        "def borrow[origin: Origin[mut=False]](ref[origin] value: Int) -> ref[origin] Int:\n    return value\n\ndef alter[origin: Origin[mut=True]](ref[origin] value: Int):\n    value = 2\n\ndef main():\n    var value = 1\n    ref alias = borrow(value)\n    alter(alias)\n",
    )
    .expect_err("an immutable reference");
    assert!(
        matches!(&error, TypeError::BadCall { func, reason }
            if func == "alter"
                && reason.contains("operand mutability 'False' doesn't match expected mutability 'True'")),
        "{error}"
    );
}

#[test]
fn checks_current_pointer_origin_aggregate_fields() {
    // Each snippet names the bundled `Pointer` and its origins (a bare
    // `Origin` binder declares the bundled `Origin`'s implicit `mut` and
    // `_mlir_origin` binders), so it links the prelude.
    assert!(
        check_with_std("struct Holder[origin: Origin]:\n    var ptr: Pointer[Int, Self.origin]\n")
            .is_ok()
    );
    assert!(check_with_std(
        "struct MutableExternal:\n    var ptr: Pointer[Int, MutUntrackedOrigin]\n\nstruct ImmutableExternal:\n    var ptr: Pointer[Int, ImmUntrackedOrigin]\n\nstruct StaticView:\n    var ptr: Pointer[Int, ImmStaticOrigin]\n"
    )
    .is_ok());
    for origin in ["MutUnsafeAnyOrigin", "ImmUnsafeAnyOrigin"] {
        let source = format!("struct Hidden:\n    var ptr: Pointer[Int, {origin}]\n");
        assert!(matches!(
            check_with_std(&source),
            Err(TypeError::Unsupported(message))
                if message.contains("cannot hide") && message.contains(origin)
        ));
    }
}

#[test]
fn removed_origin_alias_spellings_name_no_origin() {
    // Upstream removed the pre-rename origin aliases (2026-08), and the pin
    // rejects each as an unknown declaration: no library `comptime` declares
    // it, so it names no origin.
    for removed in [
        "ImmutUntrackedOrigin",
        "ImmutExternalOrigin",
        "ImmutUnsafeAnyOrigin",
        "StaticConstantOrigin",
        "ExternalOrigin",
        "MutExternalOrigin",
    ] {
        let names_no_origin = |source: &str| {
            matches!(
                check_source(source),
                Err(TypeError::TypeMismatch { found, context, .. })
                    if context == "explicit origin argument" && found.contains(removed)
            )
        };
        let source = format!(
            "def f(p: Pointer[Int, {removed}]) -> Int:\n    return p[0]\n\ndef main():\n    print(1)\n"
        );
        assert!(
            names_no_origin(&source),
            "expected {removed} to name no origin"
        );
        // A struct's origin argument resolves as a pointer's does.
        let source = format!(
            "struct S[mut: Bool, //, o: Origin[mut=mut]]:\n    def __init__(out self):\n        pass\n\ndef f(s: S[{removed}]) -> Int:\n    return 1\n\ndef main():\n    print(1)\n"
        );
        assert!(
            names_no_origin(&source),
            "expected {removed} to name no origin as a struct argument"
        );
    }
}

#[test]
fn pointer_to_place_infers_an_origin_bearing_pointer() {
    ok("def main():\n    var x = 42\n    var p = Pointer(to=x)\n    print(p[0])\n");
    ok(
        "def main():\n    var xs: List[Int] = [1, 2]\n    var p = Pointer(to=xs[0])\n    print(p[0])\n",
    );
    ok(
        "@fieldwise_init\nstruct Pair:\n    var a: Int\n    var b: Int\n\ndef main():\n    var pair = Pair(1, 2)\n    var p = Pointer(to=pair.b)\n    p[0] = 3\n",
    );
}

#[test]
fn pointer_construction_by_to_is_the_declared_initializer() {
    // Upstream's `__init__(out self, *, ref[Self.origin, …] to: Self.T)`
    // takes any `ref` argument: an rvalue materializes, as at the pin.
    ok("def main():\n    var p = Pointer(to=1 + 2)\n    print(p[])\n");
    ok("def main():\n    var x = 1\n    var p = Pointer[Int](to=x)\n    print(p[])\n");
    assert!(matches!(
        err("def main():\n    var x = 1\n    var p = Pointer(at=x)\n"),
        TypeError::BadCall { reason, .. } if reason.contains("no constructor overload matches")
    ));
    // A `ref` binding is a legal source: the minted pointer carries the
    // conservative subtree of the reference's origin (nightly §7).
    ok(
        "def main():\n    var x = 1\n    ref alias = x\n    var p = Pointer(to=alias)\n    print(p[])\n",
    );
}

#[test]
fn pointer_construction_by_a_keyword_no_rule_answers_selects_declared_initializers() {
    check_with_std(
        "def main():\n    var x = 5\n    var p = Pointer[Int, origin_of(x)](unsafe_from_address=Int(Pointer(to=x)))\n    print(p[])\n    var q = type_of(p)(unsafe_from_address=Int(p))\n    print(q[])\n",
    )
    .expect("a declared `Pointer` initializer is selected by its keyword");
    assert!(matches!(
        check_with_std(
            "def main():\n    var x = 1\n    var p = Pointer[Int, origin_of(x)](unsafe_from_address=\"a\")\n",
        ),
        Err(TypeError::BadCall { reason, .. }) if reason.contains("no constructor overload matches")
    ));
}

#[test]
fn pointer_member_no_rule_answers_resolves_to_its_declared_body() {
    check_with_std(
        "def main():\n    var x = 5\n    var p = Pointer(to=x)\n    print(p.as_imm()[])\n    var s = String()\n    p.write_to(s)\n",
    )
    .expect("`as_imm` and `write_to` resolve to their declared bodies");
}

#[test]
fn origin_bearing_pointer_writes_require_mutable_provenance() {
    ok("def main():\n    var x = 1\n    var p = Pointer(to=x)\n    p[0] = 2\n");
    assert!(matches!(
        err("def f(x: Int):\n    var p = Pointer(to=x)\n    p[0] = 1\n\ndef main():\n    f(3)\n"),
        TypeError::ImmutableBinding(_)
    ));
}

#[test]
fn origin_bearing_pointer_rejects_only_its_rule_operations() {
    // A positional subscript at any offset is the declared struct's
    // deprecated `__getitem__`, which the pin accepts with a warning.
    ok_std("def main():\n    var x = 1\n    var p = Pointer(to=x)\n    print(p[1])\n");
    // Address arithmetic and comparison are the declared struct's bodies,
    // which compare and offset any pointer's address, as at the pin.
    ok_std(
        "def main():\n    var x = 1\n    var p = Pointer(to=x)\n    var q = Pointer(to=x)\n    print(p == q, p.unsafe_offset(0) <= q)\n",
    );
    // `unsafe_free` is the declared custom-self member over any mutable
    // pointer, as at the pin, and `free` is no member of it.
    ok_std("def main():\n    var x = 1\n    var p = Pointer(to=x)\n    p.unsafe_free()\n");
    let error = err_std("def main():\n    var x = 1\n    var p = Pointer(to=x)\n    p.free()\n");
    assert!(
        matches!(&error, TypeError::NoSuchMethod { method, .. } if method == "free"),
        "got {error:?}"
    );
}

#[test]
fn returned_place_pointer_is_a_precise_escape_error() {
    assert!(matches!(
        err(
            "def escape() -> Pointer[Int, MutUntrackedOrigin]:\n    var local = 7\n    return Pointer(to=local)\n\ndef main():\n    print(1)\n"
        ),
        TypeError::PointerEscapesOrigin
    ));
}

#[test]
fn pointer_aggregates_bind_declared_origin_parameters_per_binding() {
    // A mutable place binds a symbolic or mutable field origin.
    ok(
        "@fieldwise_init\nstruct Borrowed[origin: Origin]:\n    var ptr: Pointer[Int, Self.origin]\n\ndef main():\n    var value = 42\n    var b = Borrowed(Pointer(to=value))\n    print(b.ptr[0])\n",
    );
    // An explicitly immutable field origin binds an immutable place, and
    // writes through the stored pointer stay rejected.
    ok(
        "@fieldwise_init\nstruct View[origin: Origin[mut=False]]:\n    var ptr: Pointer[Int, Self.origin]\n\ndef f(x: Int):\n    var v = View(Pointer(to=x))\n    print(v.ptr[0])\n\ndef main():\n    f(3)\n",
    );
    // A binder whose mutability is symbolic (bare `Origin`, or `Origin[mut=m]`)
    // takes it from the place, so an immutable place binds it; only a binder
    // spelled `mut=True` demands a mutable place.
    ok(
        "@fieldwise_init\nstruct Borrowed[origin: Origin]:\n    var ptr: Pointer[Int, Self.origin]\n\ndef f(x: Int):\n    var b = Borrowed(Pointer(to=x))\n    print(b.ptr[0])\n\ndef main():\n    f(3)\n",
    );
    assert!(matches!(
        err(
            "@fieldwise_init\nstruct Owned[origin: Origin[mut=True]]:\n    var ptr: Pointer[Int, Self.origin]\n\ndef f(x: Int):\n    var b = Owned(Pointer(to=x))\n\ndef main():\n    f(3)\n"
        ),
        TypeError::TypeMismatch { .. }
    ));
    assert!(matches!(
        err(
            "@fieldwise_init\nstruct View[origin: Origin[mut=False]]:\n    var ptr: Pointer[Int, Self.origin]\n\ndef f(x: Int):\n    var v = View(Pointer(to=x))\n    v.ptr[0] = 1\n\ndef main():\n    f(3)\n"
        ),
        TypeError::ImmutableBinding(_)
    ));
}

#[test]
fn pointer_to_ref_parameter_mints_the_declared_struct_binder() {
    // Upstream's iterator storage: `Pointer(to=xs)` of a `ref[Self.o] xs`
    // parameter carries the struct binder `o` exactly as the field declares
    // it, so the store type-checks by identity (bare `o` and `Self.o` field
    // spellings alike).
    ok_std(
        "struct EntryIter[m: Bool, //, o: Origin[mut=m]]:
    var src: Pointer[List[Int], Self.o]
    var index: Int

    def __init__(out self, ref[Self.o] xs: List[Int], index: Int):
        self.src = Pointer(to=xs)
        self.index = index

    def next_val(mut self) -> Int:
        var r = self.index
        self.index += 1
        return self.src[][r]

def main():
    var data = List[Int]()
    data.append(3)
    var v = EntryIter(data, 0)
    print(v.next_val())
",
    );
    ok_std(
        "struct View[m: Bool, //, o: Origin[mut=m]]:
    var src: Pointer[Int, o]

    def __init__(out self, ref[Self.o] n: Int):
        self.src = Pointer(to=n)

def main():
    var n = 7
    var v = View(n)
    print(v.src[])
",
    );
    // A plain read parameter's pointer has a fresh place origin, not the
    // initializer's fixed binder.
    assert!(matches!(
        err_std(
            "struct View[m: Bool, //, o: Origin[mut=m]]:
    var src: Pointer[Int, Self.o]

    def __init__(out self, n: Int):
        self.src = Pointer(to=n)

def main():
    var n = 7
    var v = View(n)
    print(v.src[])
"
        ),
        TypeError::TypeMismatch { context, .. } if context == "assignment target"
    ));
}

#[test]
fn checks_ref_self_return_origin() {
    assert!(check_source(
        "@fieldwise_init\nstruct Box:\n    var value: Int\n    def get(ref self) -> ref[self.value] Int:\n        return self.value\n"
    )
    .is_ok());
    assert!(matches!(
        check_source(
            "@fieldwise_init\nstruct PairBox:\n    var left: Int\n    var right: Int\n    def bad(ref self) -> ref[origin_of(self.left)] Int:\n        return self.right\n"
        ),
        Err(TypeError::ReturnsReferenceToLocal)
    ));
}

#[test]
fn structs_are_non_copyable_by_default() {
    // Move-only: copying a struct value (binding it to a new variable) is rejected;
    // a `^` transfer, or making the struct `Copyable`, is fine. Scalars copy freely.
    let nc = "@fieldwise_init\nstruct T:\n    var x: Int\n\ndef main():\n    var a: T = T(1)\n    var b: T = a\n    print(b.x)\n";
    assert!(matches!(
        check_with_std(nc),
        Err(TypeError::NonCopyable { .. })
    ));

    let moved = "@fieldwise_init\nstruct T:\n    var x: Int\n\ndef main():\n    var a: T = T(1)\n    var b: T = a^\n    print(b.x)\n";
    assert!(check_with_std(moved).is_ok());

    // `Copyable` alone permits only explicit copies and transfers: the
    // implicit place copy needs `ImplicitlyCopyable`.
    let copyable = "@fieldwise_init\nstruct T(Copyable):\n    var x: Int\n\ndef main():\n    var a: T = T(1)\n    var b: T = a\n    print(b.x)\n";
    assert!(matches!(
        check_with_std(copyable),
        Err(TypeError::ImplicitCopy {
            transferable: true,
            copyable: true,
            ..
        })
    ));
    let copyable_moved = "@fieldwise_init\nstruct T(Copyable):\n    var x: Int\n\ndef main():\n    var a: T = T(1)\n    var b: T = a^\n    print(b.x)\n";
    assert!(check_with_std(copyable_moved).is_ok());
    let implicitly_copyable = "@fieldwise_init\nstruct T(ImplicitlyCopyable):\n    var x: Int\n\ndef main():\n    var a: T = T(1)\n    var b: T = a\n    print(b.x)\n";
    assert!(check_with_std(implicitly_copyable).is_ok());

    // Scalars are Copyable.
    assert!(
        check_with_std("def main():\n    var a: Int = 1\n    var b: Int = a\n    print(a + b)\n")
            .is_ok()
    );
}

#[test]
fn only_a_compile_time_initializer_loads_a_non_copyable_reference_result() {
    let declarations = "struct NC(Movable):\n    var n: Int\n    def __init__(out self, n: Int):\n        self.n = n\n\ndef mk(n: Int) -> NC:\n    return NC(n)\n\n";

    assert!(
        check_with_std(&format!(
            "{declarations}def main():\n    comptime r = [mk(1), mk(2)][0]\n    print(r.n)\n"
        ))
        .is_ok()
    );

    assert!(matches!(
        check_with_std(&format!(
            "{declarations}def g() -> NC:\n    return [mk(1), mk(2)][0]\n\ndef main():\n    print(g().n)\n"
        )),
        Err(TypeError::NonCopyable { ty, .. }) if ty == "NC"
    ));
}

#[test]
fn ordinary_reference_result_reads_require_copyable_referents() {
    let declarations = "@fieldwise_init\nstruct Token:\n    var value: Int\n    def __deinit__(deinit self):\n        pass\n\n@fieldwise_init\nstruct Holder:\n    var token: Token\n    def get(ref self) -> ref[origin_of(self.token)] Token:\n        return self.token\n\n";

    assert!(matches!(
        check_source(&format!(
            "{declarations}def main():\n    var holder = Holder(Token(1))\n    var duplicate = holder.get()\n"
        )),
        Err(TypeError::NonCopyable { ty, context })
            if ty == "Token" && context == "variable 'duplicate'"
    ));

    assert!(check_source(&format!(
        "{declarations}def main():\n    var holder = Holder(Token(1))\n    ref alias = holder.get()\n    print(alias.value)\n"
    ))
    .is_ok());
}

#[test]
fn trait_bound_diagnostics_name_the_blocking_field_or_operation() {
    let marker = err(
        "@fieldwise_init\nstruct Item:\n    var value: Int\n\n@fieldwise_init\nstruct Box(ImplicitlyCopyable):\n    var item: Item\n",
    );
    assert!(
        marker.to_string().contains("field 'item'")
            && marker.to_string().contains("not ImplicitlyCopyable"),
        "got {marker}"
    );

    let hashable = err_std(
        "@fieldwise_init\nstruct Item:\n    var value: Int\n\ndef use[K: Hashable](key: K):\n    pass\n\ndef main():\n    var item: Item = Item(1)\n    use(item)\n",
    );
    assert!(
        hashable
            .to_string()
            .contains("does not declare Hashable conformance"),
        "got {hashable}"
    );

    let numeric = err_std(
        "def magnitude[T: Absable](value: T) -> T:\n    return abs(value)\n\ndef main():\n    print(magnitude(\"nope\"))\n",
    );
    assert!(
        numeric
            .to_string()
            .contains("does not conform to trait 'Absable'"),
        "got {numeric}"
    );
}

#[test]
fn owned_arg_consumes_but_read_and_mut_borrow() {
    let common = "@fieldwise_init\nstruct T:\n    var x: Int\n\n";
    // `owned` consumes → copying a non-Copyable value into it is rejected.
    let owned = format!(
        "{common}def take(var t: T) -> Int:\n    return t.x\n\ndef main():\n    var a: T = T(1)\n    print(take(a))\n"
    );
    assert!(matches!(
        check_with_std(&owned),
        Err(TypeError::NonCopyable { .. })
    ));
    // `owned` with `^` is a move → fine.
    let moved = format!(
        "{common}def take(var t: T) -> Int:\n    return t.x\n\ndef main():\n    var a: T = T(1)\n    print(take(a^))\n"
    );
    assert!(check_with_std(&moved).is_ok());
    // `read` (default) and `mut` borrow → no copy, fine.
    let read = format!(
        "{common}def peek(t: T) -> Int:\n    return t.x\n\ndef main():\n    var a: T = T(1)\n    print(peek(a))\n"
    );
    assert!(check_with_std(&read).is_ok());
    let mutp = format!(
        "{common}def bump(mut t: T):\n    t.x = t.x + 1\n\ndef main():\n    var a: T = T(1)\n    bump(a)\n    print(a.x)\n"
    );
    assert!(check_with_std(&mutp).is_ok());
}

#[test]
fn borrow_check_rejects_mutable_aliasing() {
    // Mutable-XOR-shared, root-sensitive: a `mut` borrow of a variable must be
    // exclusive for the call.
    let two_mut = "def f(mut a: Int, mut b: Int):\n    a = b\n\ndef main():\n    var x: Int = 5\n    f(x, x)\n";
    assert!(matches!(
        check_with_std(two_mut),
        Err(TypeError::AliasingArguments { .. })
    ));

    let mut_and_shared = "def f(mut a: Int, b: Int):\n    a = a + b\n\ndef main():\n    var x: Int = 5\n    f(x, x)\n";
    assert!(check_with_std(mut_and_shared).is_ok());

    let noncopyable = "@fieldwise_init\nstruct Box:\n    var x: Int\n\ndef f(mut a: Box, b: Box):\n    pass\n\ndef main():\n    var x = Box(5)\n    f(x, x)\n";
    assert!(matches!(
        check_with_std(noncopyable),
        Err(TypeError::AliasingArguments { .. })
    ));

    // Distinct variables, or two shared borrows, are fine.
    let distinct = "def f(mut a: Int, mut b: Int):\n    a = b\n\ndef main():\n    var x: Int = 5\n    var y: Int = 6\n    f(x, y)\n";
    assert!(check_with_std(distinct).is_ok());
    let two_shared = "def f(a: Int, b: Int) -> Int:\n    return a + b\n\ndef main():\n    var x: Int = 5\n    print(f(x, x))\n";
    assert!(check_with_std(two_shared).is_ok());
}

#[test]
fn constructor_arguments_alias_check_as_its_initializer_call() {
    // A construction is its `__init__`'s call: the pin rejects `P(s, s)`
    // over a `mut` and a read slot, and accepts disjoint fields, a
    // temporary, register-passable reads, and a consuming copy.
    let prelude = "@fieldwise_init\nstruct S(Copyable, Movable):\n    var v: Int\n\n@fieldwise_init\nstruct Q(Movable):\n    var x: S\n    var y: S\n\nstruct P:\n    var a: Int\n    def __init__(out self, mut a: S, b: S):\n        self.a = a.v + b.v\n\nstruct I:\n    var a: Int\n    def __init__(out self, mut a: Int, b: Int):\n        self.a = a + b\n\nstruct T:\n    var a: String\n    def __init__(out self, mut a: String, var b: String):\n        self.a = a + b\n\n";
    ok_std(&format!(
        "{prelude}def main():\n    var q = Q(S(1), S(2))\n    var i = 3\n    var s = String(\"x\")\n    print(P(q.x, q.y).a, P(q.x, S(i)).a, I(i, i).a, T(s, s).a)\n"
    ));
    assert!(matches!(
        err_std(&format!(
            "{prelude}def main():\n    var s = S(1)\n    print(P(s, s).a)\n"
        )),
        TypeError::AliasingArguments { .. }
    ));
}

#[test]
fn consuming_slot_copies_its_place_before_a_mutable_borrow() {
    // A consuming slot copies its place out before the callee runs, so it
    // overlaps no `mut` access in the same call whatever the type — the pin
    // accepts all three of these. A *read* slot still borrows, so the nominal
    // read alias below remains an error.
    ok_std(
        "def bump(mut a: String, var b: String):\n    a = b^\n\ndef main():\n    var s = String(\"x\")\n    bump(s, s)\n    print(s)\n",
    );
    ok_std(
        "def main():\n    var xs = List[String]()\n    xs.append(String(\"a\"))\n    xs.append(String(\"b\"))\n    xs[0] = xs[1]\n    print(xs[0])\n",
    );
    ok_std(
        "def take(mut a: List[String], var b: String):\n    a[0] = b^\n\ndef main():\n    var xs = List[String]()\n    xs.append(String(\"a\"))\n    xs.append(String(\"b\"))\n    take(xs, xs[1])\n    print(xs[0])\n",
    );
    assert!(matches!(
        err_std(
            "def bump(mut a: String, b: String):\n    a = b\n\ndef main():\n    var s = String(\"x\")\n    bump(s, s)\n    print(s)\n"
        ),
        TypeError::AliasingArguments { .. }
    ));
}

#[test]
fn borrow_check_rejects_move_while_borrowed() {
    // Moving a variable (`^`) while it is also borrowed in the same call is a
    // conflict (can't move an aliased value).
    let common = "@fieldwise_init\nstruct T:\n    var x: Int\n\n";
    let mut_and_move = format!(
        "{common}def f(mut a: T, var b: T):\n    a.x = b.x\n\ndef main():\n    var p: T = T(1)\n    f(p, p^)\n"
    );
    assert!(matches!(
        check_source(&mut_and_move),
        Err(TypeError::AliasingArguments { .. })
    ));
}

#[test]
fn deinit_self_is_the_current_destructor_convention() {
    // Current Mojo spells the destructor receiver `deinit self`; the older
    // `deinit self` is the current consuming destructor receiver.
    let deinit = "@fieldwise_init\nstruct R:\n    var id: Int\n    def __deinit__(deinit self):\n        print(self.id)\n\ndef main():\n    var a: R = R(1)\n    print(a.id)\n";
    assert!(check_source(deinit).is_ok());
    let owned = "@fieldwise_init\nstruct R:\n    var id: Int\n    def __deinit__(deinit self):\n        print(self.id)\n\ndef main():\n    var a: R = R(1)\n    print(a.id)\n";
    assert!(check_source(owned).is_ok());
}

#[test]
fn borrow_check_is_place_sensitive() {
    // Field-aware: two `mut` borrows of *disjoint* fields of the same variable are
    // fine. An overlapping read of a Copyable value is materialized before the
    // exclusive access, matching Mojo's call semantics.
    let common = "@fieldwise_init\nstruct P(Copyable):\n    var a: Int\n    var b: Int\n\n";
    let disjoint = format!(
        "{common}def f(mut x: Int, mut y: Int):\n    x = y\n\ndef main():\n    var p: P = P(1, 2)\n    f(p.a, p.b)\n    print(p.a)\n"
    );
    assert!(
        check_source(&disjoint).is_ok(),
        "disjoint fields must be allowed"
    );

    let same_field = format!(
        "{common}def f(mut x: Int, y: Int):\n    x = y\n\ndef main():\n    var p: P = P(1, 2)\n    f(p.a, p.a)\n    print(p.a)\n"
    );
    assert!(check_source(&same_field).is_ok());

    let whole_vs_field = format!(
        "{common}def g(mut x: P, y: Int):\n    pass\n\ndef main():\n    var p: P = P(1, 2)\n    g(p, p.a)\n    print(p.a)\n"
    );
    assert!(check_source(&whole_vs_field).is_ok());
}

// --- Operator overloading (dunder dispatch) ---

const VEC2: &str = "@fieldwise_init\nstruct Vec2(Sized, Writable):\n    var x: Int\n    def __add__(self, o: Vec2) -> Vec2:\n        return Vec2(self.x + o.x)\n    def __eq__(self, o: Vec2) -> Bool:\n        return self.x == o.x\n    def __getitem__(self, i: Int) -> Int:\n        return self.x\n    def __len__(self) -> Int:\n        return 1\n    def write_to(self, mut writer: Some[Writer]):\n        writer.write(self.x)\n    def __contains__(self, v: Int) -> Bool:\n        return self.x == v\n\n";

#[test]
fn dunder_dispatch_type_checks_operators_and_builtins() {
    // A struct with the right dunders participates in `+`, `==`, subscript, `len`,
    // `String`, and `in` — each typed by the dunder's signature.
    ok_std(&format!(
        "{VEC2}def main():\n    var a: Vec2 = Vec2(1)\n    var b: Vec2 = a + a\n    var e: Bool = a == b\n    var i: Int = a[0]\n    var n: Int = len(a)\n    var s: String = String(a)\n    var m: Bool = 3 in a\n"
    ));
}

#[test]
fn operator_without_dunder_is_rejected() {
    // A struct that doesn't define the operator's dunder still fails to type-check.
    let e = err(
        "@fieldwise_init\nstruct P:\n    var x: Int\n\ndef main():\n    var a: P = P(1)\n    var b: P = a + a\n",
    );
    assert!(matches!(e, TypeError::BadOperator { .. }), "got {e:?}");
    // `!=` is NOT auto-derived from `__eq__` (strict subset — Mojo requires `__ne__`).
    let e = err(
        "@fieldwise_init\nstruct Q:\n    var x: Int\n    def __eq__(self, o: Q) -> Bool:\n        return self.x == o.x\n\ndef main():\n    var m: Bool = Q(1) != Q(2)\n",
    );
    assert!(matches!(e, TypeError::BadOperator { .. }), "got {e:?}");
}

#[test]
fn len_of_a_string_literal_is_unavailable() {
    // Upstream's `len` declares an `@unavailable` overload over a string
    // (bytes, codepoints, or grapheme clusters?); the literal selects it
    // like `String`/`StringSpan`.
    let e = err_std("def main():\n    var n: Int = len(\"abc\")\n");
    assert!(
        matches!(&e, TypeError::Unavailable(message) if message.contains("`len(String/StringSpan)` is not supported")),
        "got {e:?}"
    );
}

#[test]
fn len_dunder_must_return_int() {
    // `len(x)` requires a `Sized` argument, whose `__len__` returns `Int`; a
    // wrong return type breaks the conformance.
    let e = err_std(
        "@fieldwise_init\nstruct Bad(Sized):\n    var x: Int\n    def __len__(self) -> String:\n        return \"nope\"\n\ndef main():\n    var n: Int = len(Bad(1))\n",
    );
    assert!(
        matches!(e, TypeError::TraitMethodMismatch { .. }),
        "got {e:?}"
    );
}

#[test]
fn setitem_dunder_typing_and_errors() {
    // `c[i] = e` without `__setitem__` writes through the getter's result,
    // which a value getter does not offer.
    let e = err_std(
        "@fieldwise_init\nstruct P:\n    var a: Int\n    def __getitem__(self, i: Int) -> Int:\n        return self.a\n\ndef main():\n    var p: P = P(1)\n    p[0] = 9\n",
    );
    assert!(matches!(e, TypeError::ImmutableBinding(_)), "got {e:?}");
    // A setter needs a getter: its result is the stored value's type.
    let e = err_std(
        "@fieldwise_init\nstruct P:\n    var a: Int\n    def __setitem__(mut self, i: Int, v: Int):\n        self.a = v\n\ndef main():\n    var p: P = P(1)\n    p[0] = 9\n",
    );
    assert!(matches!(e, TypeError::SetterWithoutGetter(_)), "got {e:?}");
    // The getter is resolved over the indices, so its arity is checked.
    let e = err_std(
        "@fieldwise_init\nstruct P:\n    var a: Int\n    def __getitem__(self, i: Int, j: Int) -> Int:\n        return self.a\n    def __setitem__(mut self, i: Int, v: Int):\n        self.a = v\n\ndef main():\n    var p: P = P(1)\n    p[0] = 9\n",
    );
    assert!(matches!(e, TypeError::BadCall { .. }), "got {e:?}");
    // A well-formed `__setitem__` type-checks, whatever its `self` convention.
    ok_std(
        "@fieldwise_init\nstruct P:\n    var a: Int\n    def __getitem__(self, i: Int) -> Int:\n        return self.a\n    def __setitem__(mut self, i: Int, v: Int):\n        self.a = v\n\ndef main():\n    var p: P = P(1)\n    p[0] = 9\n",
    );
    ok_std(
        "@fieldwise_init\nstruct P:\n    var a: Int\n    def __getitem__(self, i: Int) -> Int:\n        return self.a\n    def __setitem__(self, i: Int, v: Int):\n        pass\n\ndef main():\n    var p: P = P(1)\n    p[0] = 9\n",
    );

    // Slice and mixed-dimensional assignment use the same checked contract.
    ok_std(
        "@fieldwise_init\nstruct Grid:\n    var a: Int\n    def __getitem__(self, row: Int, columns: Slice) -> Int:\n        return self.a\n    def __setitem__(mut self, row: Int, columns: Slice, value: Int):\n        self.a = value\n\ndef main():\n    var grid = Grid(0)\n    grid[3, 1:8:2] = 9\n",
    );
    let e = err_std(
        "@fieldwise_init\nstruct Grid:\n    var a: Int\n    def __getitem__(self, row: Int, columns: Slice) -> Int:\n        return self.a\n    def __setitem__(mut self, row: Int, columns: Slice, value: Int):\n        self.a = value\n\ndef main():\n    var grid = Grid(0)\n    grid[3, 1:8:2] = \"wrong\"\n",
    );
    assert!(
        matches!(
            e,
            TypeError::TypeMismatch { .. } | TypeError::BadCall { .. }
        ),
        "got {e:?}"
    );

    // Generic setter parameters are inferred from the element-typed value.
    ok_std(
        "@fieldwise_init\nstruct Sink:\n    var value: Int\n    def __getitem__(self, index: Int) -> Bool:\n        return self.value != 0\n    def __setitem__[T: Copyable & Deinitable](mut self, index: Int, value: T):\n        self.value = index\n\ndef main():\n    var sink = Sink(0)\n    sink[42] = True\n",
    );
}

#[test]
fn slice_literals_do_not_use_user_implicit_conversions() {
    ok(include_str!(
        "../conformance/fixtures/index_implicit_conversion.mojo"
    ));
    let source = include_str!("../conformance/fixtures/slice_implicit_conversion_rejected.mojo");
    assert!(matches!(
        err_std(source),
        TypeError::BadCall { .. } | TypeError::TypeMismatch { .. }
    ));
}

#[test]
fn setter_value_passes_by_the_first_setters_name() {
    // The store passes its element-typed value as `value=`, the first
    // setter's last argument: the keyword-only overload is selected.
    ok(include_str!(
        "../conformance/fixtures/setter_value_by_keyword.mojo"
    ));

    // A positional-only value parameter is never viable for a store.
    assert!(matches!(
        err(
            "@fieldwise_init\nstruct Sink:\n    var value: Int\n    def __getitem__(self, index: Int) -> Int:\n        return self.value\n    def __setitem__(mut self, index: Int, value: Int, /):\n        self.value = value\n\ndef main():\n    var sink = Sink(0)\n    sink[1] = 2\n"
        ),
        TypeError::BadCall { .. }
    ));

    // A right-hand side is converted to the getter's result type first.
    assert!(matches!(
        err(
            "@fieldwise_init\nstruct Sink:\n    var value: Int\n    def __getitem__(self, index: Int) -> Int:\n        return self.value\n    def __setitem__(mut self, index: Int, value: Int):\n        self.value = value\n\ndef main():\n    var sink = Sink(0)\n    sink[1] = \"wrong\"\n"
        ),
        TypeError::TypeMismatch { .. }
    ));
}

/// The store accessor pair the subscript `expression` is a place of.
fn subscript_store(
    expression: &mojito::checked::CheckedExpr,
) -> Option<&mojito::checked::CheckedSubscriptStore> {
    match expression.op.subscript_lvalue()? {
        mojito::checked::CheckedSubscriptLValue::Store(pair) => Some(pair),
        mojito::checked::CheckedSubscriptLValue::WriteBack(_)
        | mojito::checked::CheckedSubscriptLValue::Set { .. } => None,
    }
}

#[test]
fn augmented_subscript_retains_distinct_getter_and_setter_contracts() {
    let source = include_str!("../conformance/fixtures/augmented_subscript_contract.mojo");
    let program = checked_with_std(source).expect("check");
    let (ctx, checked) = (program.context(), program.checked());
    let expression = checked
        .expressions()
        .iter()
        .find(|expression| subscript_store(expression).is_some())
        .expect("augmented subscript checked node");
    let pair = subscript_store(expression).expect("augmented pair");
    assert!(pair.getter.target.starts_with("Counter.__getitem__"));
    assert!(
        pair.setter
            .as_ref()
            .is_some_and(|setter| setter.target.starts_with("Counter.__setitem__"))
    );
    assert!(pair.operand_ty.is_int(ctx));
    assert!(pair.result_ty.is_int(ctx));
    // The place's own call is the getter's. The setter is a call of its own.
    assert!(
        expression
            .op
            .callee()
            .and_then(|callee| callee.contract.as_ref())
            .is_some_and(|contract| contract.target.starts_with("Counter.__getitem__"))
    );
}

#[test]
fn augmented_subscript_freezes_distinct_getter_and_setter_value_adjustments() {
    use mojito::checked::CheckedCallValueAdjustment;

    let source = "struct Wrapped(Copyable, Movable):\n    var value: Int\n    @implicit\n    def __init__(out self, value: Int):\n        self.value = value\n\n@fieldwise_init\nstruct Box:\n    var value: Int\n    def __getitem__(self, index: Wrapped) -> Int:\n        return self.value + index.value\n    def __setitem__(mut self, index: Int, value: Int):\n        self.value = value + index\n\ndef index() -> Int:\n    return 2\n\ndef main():\n    var box = Box(1)\n    box[index()] += 3\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    let pair = checked
        .expressions()
        .iter()
        .find_map(subscript_store)
        .expect("augmented pair");
    let getter_index = &pair.getter.boundary.arguments[0];
    assert!(
        matches!(
        getter_index.adjustments.as_slice(),
        [CheckedCallValueAdjustment::ImplicitConversion(conversion)]
            if conversion.constructor.as_str().starts_with("Wrapped")
        ),
        "getter adjustments: {:?}",
        getter_index.adjustments
    );
    let setter = pair.setter.as_ref().expect("value getter needs setter");
    let setter_index = &setter.boundary.arguments[0];
    assert!(
        setter_index.adjustments.is_empty(),
        "{:?}",
        setter_index.adjustments
    );
    assert_eq!(getter_index.value_source, setter_index.value_source);
}

#[test]
fn augmented_subscript_converts_no_indexer_to_a_setter_int() {
    // The setter's `Int` index takes no other `Indexer`, as at the pin
    // ("cannot be converted from 'Axis' to 'Int'").
    let source = "@fieldwise_init\nstruct Axis(Indexer):\n    var value: Int\n    def __mlir_index__(self) -> __mlir_type.index:\n        return self.value.__mlir_index__()\n\n@fieldwise_init\nstruct Box:\n    var value: Int\n    def __getitem__(self, index: Axis) -> Int:\n        return self.value\n    def __setitem__(mut self, index: Int, value: Int):\n        self.value = value + index\n\ndef main():\n    var box = Box(1)\n    var axis = Axis(0)\n    box[axis] += 2\n";
    assert!(matches!(err_std(source), TypeError::BadCall { .. }));
}

#[test]
fn augmented_subscript_call_effects_remain_attached_to_their_call() {
    let source = "@fieldwise_init\nstruct Box:\n    var value: Int\n    var seen: Int\n    def __getitem__(self, mut index: Int) -> Int:\n        index += 1\n        return self.value\n    def __setitem__(mut self, index: Int, value: Int):\n        self.seen = index\n        self.value = value\n\ndef main():\n    var box = Box(40, -1)\n    var index = 0\n    box[index] += 2\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    let pair = checked
        .expressions()
        .iter()
        .find_map(subscript_store)
        .expect("augmented pair");
    assert_ne!(
        pair.getter.boundary.arguments[0].invalidations,
        [] as [mojito::checked::InteriorInvalidation; 0]
    );
    assert_eq!(
        pair.setter
            .as_ref()
            .expect("value getter needs setter")
            .boundary
            .arguments[0]
            .invalidations,
        [] as [mojito::checked::InteriorInvalidation; 0]
    );
}

#[test]
fn augmented_subscript_mutable_reference_getter_writes_without_a_setter() {
    let source = "@fieldwise_init\nstruct Box:\n    var value: Int\n    def __getitem__(mut self, index: Int) -> ref[origin_of(self.value)] Int:\n        return self.value\n\ndef main():\n    var box = Box(40)\n    box[0] += 2\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    let pair = checked
        .expressions()
        .iter()
        .find_map(subscript_store)
        .expect("augmented pair");
    let reference = (pair.getter.reference_result.as_ref()).expect("reference getter");
    assert!(reference.is_mutable(program.context()));
    assert!(pair.setter.is_none());
}

#[test]
fn augmented_subscript_rejects_an_immutable_reference_getter() {
    let source = "@fieldwise_init\nstruct Box:\n    var marker: Int\n    def __getitem__[origin: Origin[mut=False]](\n        self, ref[origin] index: Int\n    ) -> ref[origin] Int:\n        return index\n\ndef main():\n    var box = Box(0)\n    var index = 40\n    box[index] += 2\n";
    let error = err(source);
    assert!(
        matches!(
            &error,
            TypeError::ImmutableInPlaceDestination(message)
                if message.contains("immutable reference returned by '__getitem__'")
        ),
        "unexpected error: {error:?}"
    );
}

#[test]
fn multi_index_subscript_converts_no_indexer_to_an_int_position() {
    // Each position takes its declared type: an `Indexer` at an `Int`
    // position does not convert, as at the pin ("value passed to 'column'
    // cannot be converted from 'Axis' to 'Int'").
    let source = "@fieldwise_init\nstruct Axis(Indexer):\n    var value: Int\n    def __mlir_index__(self) -> __mlir_type.index:\n        return self.value.__mlir_index__()\n\n@fieldwise_init\nstruct Grid:\n    var value: Int\n    def __getitem__(self, row: Axis, column: Int) -> Int:\n        return row.value + column\n    def __setitem__(mut self, row: Axis, column: Int, value: Int):\n        self.value = row.value + column + value\n\ndef main():\n    var grid = Grid(0)\n    print(grid[Axis(1), Axis(2)])\n    grid[Axis(3), Axis(4)] = 5\n";
    assert!(matches!(err_std(source), TypeError::BadCall { .. }));
}

#[test]
fn checked_subscript_retains_the_selected_call_contract() {
    let source = "@fieldwise_init\nstruct Box(Copyable, Movable):\n    var value: Int\n    def __getitem__(\n        ref self, mut index: Int\n    ) raises -> ref[origin_of(self.value)] Int:\n        if index < 0:\n            raise Error(\"negative\")\n        index += 1\n        return self.value\n\ndef main():\n    var box = Box(40)\n    var index = 0\n    try:\n        print(box[index])\n    except error:\n        pass\n";
    let program = checked_with_std(source).expect("check");
    let (ctx, checked) = (program.context(), program.checked());
    let contract = own_expressions(checked)
        .find_map(|expression| {
            matches!(expression.op, mojito::checked::CheckedOp::Index { .. })
                .then(|| expression.op.callee()?.contract.as_deref())?
        })
        .expect("selected Index contract");
    assert_eq!(contract.target, "Box.__getitem__");
    assert!(contract.raises.is_some_and(|raised| raised.is_error(ctx)));
    assert!(contract.receiver_requires_place);
    assert_eq!(
        contract.receiver_convention,
        Some(mojito::ast::ArgConvention::Ref)
    );
    assert_eq!(contract.arguments.len(), 1);
    assert_eq!(
        contract.arguments[0].source,
        mojito::checked::CheckedCallArgumentSource::Positional(0)
    );
    assert!(contract.arguments[0].requires_place);
    assert_eq!(
        contract.arguments[0].convention,
        Some(mojito::ast::ArgConvention::Mut)
    );
    assert!(contract.reference_result.is_some());
}

#[test]
fn subscript_contract_rejects_overlapping_mutable_receiver_and_argument() {
    assert!(matches!(
        check_with_std(include_str!(
            "../conformance/fixtures/subscript_mutable_aliasing.mojo"
        )),
        Err(TypeError::AliasingArguments { .. })
    ));
}

#[test]
fn user_iterator_protocol_typing() {
    // A struct with a valid `__iter__` → iterator (a raising `__next__`) is iterable.
    ok_std(
        "@fieldwise_init\nstruct StopIteration:\n    pass\n\n@fieldwise_init\nstruct I:\n    var c: Int\n    var s: Int\n    def __next__(mut self) raises StopIteration -> Int:\n        if self.c >= self.s:\n            raise StopIteration()\n        var v: Int = self.c\n        self.c = self.c + 1\n        return v\n\n@fieldwise_init\nstruct C:\n    var n: Int\n    def __iter__(self) -> I:\n        return I(0, self.n)\n\ndef main():\n    for x in C(3):\n        print(x)\n",
    );
    // A nonraising `__next__` is upstream's removed bounded protocol, even
    // beside a `__len__`.
    assert!(matches!(
        err_std(
            "@fieldwise_init\nstruct I:\n    var c: Int\n    var s: Int\n    def __len__(self) -> Int:\n        return self.s - self.c\n    def __next__(mut self) -> Int:\n        var v: Int = self.c\n        self.c = self.c + 1\n        return v\n\n@fieldwise_init\nstruct C:\n    var n: Int\n    def __iter__(self) -> I:\n        return I(0, self.n)\n\ndef main():\n    for x in C(3):\n        print(x)\n"
        ),
        TypeError::IteratorProtocol(ref message)
            if message == "'I' does not implement the '__has_next__' method"
    ));
    // No `__iter__` → not iterable.
    assert!(matches!(
        err_std(
            "@fieldwise_init\nstruct P:\n    var x: Int\n\ndef main():\n    for i in P(1):\n        print(i)\n"
        ),
        TypeError::NoSuchMethod { .. }
    ));
    // The iterator's `__next__` must be `mut self` (it advances).
    assert!(matches!(
        err_std(
            "@fieldwise_init\nstruct StopIteration:\n    pass\n\n@fieldwise_init\nstruct I:\n    var c: Int\n    def __next__(self) raises StopIteration -> Int:\n        raise StopIteration()\n        return 0\n@fieldwise_init\nstruct C:\n    var n: Int\n    def __iter__(self) -> I:\n        return I(0)\n\ndef main():\n    for x in C(1):\n        print(x)\n"
        ),
        TypeError::TypeMismatch { .. }
    ));
}

#[test]
fn raising_iterator_protocol_ends_on_its_typed_error_without_len() {
    let source = "@fieldwise_init\nstruct StopIteration:\n    var marker: Int\n\n@fieldwise_init\nstruct I:\n    var current: Int\n    var end: Int\n    def __next__(mut self) raises StopIteration -> Int:\n        if self.current >= self.end:\n            raise StopIteration(0)\n        var result = self.current\n        self.current += 1\n        return result\n\n@fieldwise_init\nstruct C:\n    var end: Int\n    def __iter__(self) -> I:\n        return I(0, self.end)\n\ndef main():\n    for value in C(3):\n        print(value)\n";
    let program = checked_with_std(source).expect("check value-yielding iterator");
    let (ctx, checked) = (program.context(), program.checked());
    let value = *own_declaring(checked, "value")
        .first()
        .expect("loop binding");
    assert!(value.binding_ty.is_some_and(|ty| ty.is_int(ctx)));

    // The pin ends the loop on whatever `__next__` raises, not only on
    // `StopIteration`.
    checked_with_std(
        "@fieldwise_init\nstruct OtherError:\n    var marker: Int\n\n@fieldwise_init\nstruct I:\n    var current: Int\n    def __next__(mut self) raises OtherError -> Int:\n        raise OtherError(0)\n        return self.current\n\n@fieldwise_init\nstruct C:\n    var end: Int\n    def __iter__(self) -> I:\n        return I(self.end)\n\ndef main():\n    for value in C(3):\n        print(value)\n",
    )
    .expect("an iterator raising another error type");
}

/// The loop protocols `checked` records outside the bundled library.
fn own_iteration_protocols(
    checked: &mojito::checked::CheckedProgram,
) -> Vec<mojito::checked::IterationProtocol> {
    checked
        .tables()
        .statements
        .iter()
        .filter(|statement| !from_library(statement.module.as_deref()))
        .filter_map(|statement| match &statement.op {
            mojito::checked::CheckedStmtOp::For { protocol, .. } => protocol.as_deref().cloned(),
            _ => None,
        })
        .chain(own_expressions(checked).flat_map(|expression| {
            match &expression.op {
                mojito::checked::CheckedOp::Comprehension { clauses, .. } => clauses
                    .iter()
                    .filter_map(|clause| match clause {
                        mojito::checked::CheckedComprehensionClause::For { protocol, .. } => {
                            protocol.as_deref().cloned()
                        }
                        mojito::checked::CheckedComprehensionClause::If(_) => None,
                    })
                    .collect(),
                _ => Vec::new(),
            }
        }))
        .collect()
}

#[test]
fn borrowed_loop_element_reference_names_the_source_place() {
    let element = PayloadSeg::Interior(PayloadTag::Known("element".to_string()));
    for (source, owner) in [
        (
            "def main():\n    var xs: List[String] = [\"a\", \"b\"]\n    var out = String(\"\")\n    for k in xs:\n        out += k\n    print(out)\n",
            "xs",
        ),
        (
            "def main():\n    var d: Dict[String, Int] = {\"one\": 1}\n    var out = String(\"\")\n    for k in d.keys():\n        out += k\n    print(out)\n",
            "d",
        ),
    ] {
        let program = checked_with_std(source).expect("check borrowed loop");
        let (ctx, checked) = (program.context(), program.checked());
        let root = own_declaring(checked, owner)[0]
            .binding
            .expect("source binding");
        let [protocol] = own_iteration_protocols(checked)
            .try_into()
            .expect("one loop protocol");
        let reference = protocol
            .next
            .reference_result
            .as_ref()
            .expect("reference-yielding __next__");
        let is_element = |origin| {
            place_parts(ctx, origin)
                .is_some_and(|(owner, path)| owner == root && path.contains(&element))
        };
        assert!(
            is_element(reference.origin.uncast(ctx)),
            "{owner}: element origin {:?}",
            reference.origin
        );
        let iterator = (protocol.iterator_ty.non_pointer_struct(ctx)).expect("struct iterator");
        assert!(
            !iterator.args.iter().any(|argument| matches!(
                argument,
                PayloadTyArg::Origin(origin) if {
                    let root = root_and_path(ctx, origin.uncast(ctx)).0;
                    root.decl_ref(ctx).is_some() || root.isa::<SelfOriginAttr>(ctx)
                }
            )),
            "{owner}: iterator {}",
            spelled(ctx, protocol.iterator_ty)
        );
        if owner == "xs" {
            assert!(
                protocol
                    .borrowed_origin
                    .is_some_and(|origin| places(ctx, origin).into_iter().any(is_element)),
                "loan {:?}",
                protocol.borrowed_origin
            );
        }
    }

    // A generic body's element keeps the enclosing binder, as the explicit
    // `xs.__iter__().__next__()` does.
    let program = checked_with_std(
        "def join[o: ImmOrigin](xs: Span[String, o]) -> String:\n    var out = String(\"\")\n    for k in xs:\n        out += k\n    return out\n",
    )
    .expect("check generic borrowed loop");
    let (ctx, checked) = (program.context(), program.checked());
    let [protocol] = own_iteration_protocols(checked)
        .try_into()
        .expect("one loop protocol");
    let reference = protocol
        .next
        .reference_result
        .as_ref()
        .expect("reference-yielding __next__");
    assert!(
        reference.origin.uncast(ctx).decl_ref(ctx).is_some(),
        "generic element origin {:?}",
        reference.origin
    );
}

#[test]
fn iterator_protocol_respects_conditional_method_availability() {
    let prelude = "@fieldwise_init\nstruct StopIteration:\n    pass\n\n@fieldwise_init\nstruct Token(Movable):\n    var value: Int\n\n";

    // Merely finding `__iter__` by name is insufficient: its receiver
    // specialization must satisfy the method's `where` clause.
    let unavailable_iter = format!(
        "{prelude}@fieldwise_init\nstruct I:\n    var index: Int\n    def __next__(mut self) raises StopIteration -> Int:\n        raise StopIteration()\n        return 0\n\n@fieldwise_init\nstruct C[T: Movable]:\n    var marker: Int\n    def __iter__(self) -> I where conforms_to(Self.T, Copyable):\n        return I(0)\n\ndef main():\n    var values = C[Token](0)\n    for value in values:\n        print(value)\n"
    );
    assert!(matches!(
        err(&unavailable_iter),
        TypeError::TypeMismatch { ref context, .. }
            if context == "for-loop iterator selection"
    ));

    // The same specialization rule applies after normalization to the
    // advancing operation.
    let unavailable_next = format!(
        "{prelude}@fieldwise_init\nstruct I[T: Movable]:\n    var index: Int\n    def __next__(mut self) raises StopIteration -> Int where conforms_to(Self.T, Copyable):\n        raise StopIteration()\n        return 0\n\n@fieldwise_init\nstruct C[T: Movable]:\n    var marker: Int\n    def __iter__(self) -> I[Self.T]:\n        return I[Self.T](0)\n\ndef main():\n    var values = C[Token](0)\n    for value in values:\n        print(value)\n"
    );
    assert!(matches!(
        err(&unavailable_next),
        TypeError::NoSuchMethod { ref method, .. } if method == "__next__"
    ));

    // An available `__len__` does not rescue a nonraising `__next__`.
    let nonraising_next = format!(
        "{prelude}@fieldwise_init\nstruct I[T: Movable]:\n    var index: Int\n    def __len__(self) -> Int:\n        return 0\n    def __next__(mut self) -> Int:\n        return 0\n\n@fieldwise_init\nstruct C[T: Movable]:\n    var marker: Int\n    def __iter__(self) -> I[Self.T]:\n        return I[Self.T](0)\n\ndef main():\n    var values = C[Token](0)\n    for value in values:\n        print(value)\n"
    );
    assert!(matches!(
        err(&nonraising_next),
        TypeError::IteratorProtocol(ref message)
            if message.ends_with("does not implement the '__has_next__' method")
    ));
}

#[test]
fn raising_iter_normalization_obeys_the_enclosing_effect_context() {
    let declarations = "@fieldwise_init\nstruct StopIteration:\n    pass\n\n@fieldwise_init\nstruct IterError:\n    var code: Int\n\n@fieldwise_init\nstruct I:\n    var index: Int\n    def __next__(mut self) raises StopIteration -> Int:\n        raise StopIteration()\n        return 0\n\n@fieldwise_init\nstruct C:\n    var marker: Int\n    def __iter__(self) raises IterError -> I:\n        raise IterError(self.marker)\n        return I(0)\n\n";

    assert!(matches!(
        err(&format!(
            "{declarations}def main():\n    for value in C(7):\n        print(value)\n"
        )),
        TypeError::UnhandledRaise(operation)
            if operation.contains("implicit call") && operation.contains("C.__iter__")
    ));

    ok(&format!(
        "{declarations}def run() raises IterError:\n    for value in C(7):\n        print(value)\n"
    ));
    ok(&format!(
        "{declarations}def main():\n    try:\n        for value in C(7):\n            print(value)\n    except error:\n        print(error.code)\n"
    ));
}

/// A truthiness test is its operand's `x.__bool__()` call, as upstream's
/// IR generation emits it: a raising `__bool__` needs a raising context in
/// a condition and under `not` alike, and its contract rides on the
/// `Truthy` node wrapping the operand.
#[test]
fn truthiness_test_is_a_bool_call_in_the_enclosing_effect_context() {
    let declarations = "struct R(Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __bool__(self) raises -> Bool:\n        return self.v != 0\n\n";
    let raising = |error: TypeError| matches!(error, TypeError::UnhandledRaise(operation) if operation.contains("__bool__"));
    assert!(raising(
        check_with_std(&format!(
            "{declarations}def t(r: R) -> Int:\n    if r:\n        return 1\n    return 0\n"
        ))
        .expect_err("a raising `__bool__` in a non-raising condition")
    ));
    assert!(raising(
        check_with_std(&format!(
            "{declarations}def t(r: R) -> Bool:\n    return not r\n"
        ))
        .expect_err("a raising `__bool__` under a non-raising `not`")
    ));
    let program = checked_with_std(&format!(
        "{declarations}def t(r: R) raises -> Int:\n    if r:\n        return 1\n    return 0\n"
    ))
    .expect("a raising `__bool__` in a raising condition checks");
    let checked = program.checked();
    let calls: Vec<_> = own_expressions(checked)
        .filter_map(|expression| match &expression.op {
            CheckedOp::Implicit {
                op: ImplicitOp::Truthy(Some(call)),
                ..
            } => Some(call.call.target.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(calls, vec!["R.__bool__".to_string()]);
}

#[test]
fn unsafe_pointer_typing() {
    // alloc + index read/write + free type-check.
    ok_std(
        "from std.memory.alloc import unsafe_alloc\n\ndef main():\n    var p: Pointer[Int, MutUntrackedOrigin] = unsafe_alloc[Int](4)\n    p[0] = 1\n    var x: Int = p[0]\n    p.unsafe_free()\n",
    );
    // `unsafe_alloc` needs an Int count.
    assert!(matches!(
        err_std(
            "from std.memory.alloc import unsafe_alloc\n\ndef main():\n    var p: Pointer[Int, MutUntrackedOrigin] = unsafe_alloc[Int](\"x\")\n"
        ),
        TypeError::TypeMismatch { .. }
    ));
    // A complete parameterized type is a type value, which a `var` cannot
    // hold…
    assert!(matches!(
        err_std("def main():\n    var x = Pointer[Int, MutUntrackedOrigin]\n    print(1)\n"),
        TypeError::DynamicTypeValue(_)
    ));
    // …and one leaving `origin` open fails to infer it first, as the pin does.
    assert!(matches!(
        err("def main():\n    var x = Pointer[Int]\n    print(1)\n"),
        TypeError::CannotInferParam { ref name, ref param } if name == "Pointer" && param == "origin"
    ));
    // A store must match the pointee type.
    assert!(matches!(
        err_std(
            "from std.memory.alloc import unsafe_alloc\n\ndef main():\n    var p: Pointer[Int, MutUntrackedOrigin] = unsafe_alloc[Int](1)\n    p[0] = \"no\"\n"
        ),
        TypeError::TypeMismatch { .. }
    ));
}

#[test]
fn unsafe_pointer_is_an_unknown_name() {
    // The pin declares no `UnsafePointer`, so every spelling of it is an
    // unknown name, and a user's own struct of that name is ordinary.
    for source in [
        "def f(p: UnsafePointer[Int, _]) -> Int:\n    return p[]\n",
        "def main():\n    var p: UnsafePointer[Int, MutUntrackedOrigin]\n",
        "def f() -> UnsafePointer[Int, MutUntrackedOrigin]:\n    return Pointer[Int, MutUntrackedOrigin]()\n",
    ] {
        assert!(
            matches!(err_std(source), TypeError::UnknownType(ref name) if name == "UnsafePointer"),
            "{source}"
        );
    }
    err_std("def main():\n    var x = 5\n    var p = UnsafePointer(to=x)\n");
    err_std("def main():\n    var p = UnsafePointer[Int].alloc(1)\n");
    ok_std(
        "@fieldwise_init\nstruct UnsafePointer(Copyable):\n    var n: Int\n\ndef show(p: UnsafePointer) -> Int:\n    return p.n\n\ndef main():\n    print(show(UnsafePointer(3)))\n",
    );
}

#[test]
fn pointer_names_resolve_to_one_builtin_type() {
    // `origin` has no default: a type position leaving it open fails to
    // infer it, as a local, a field, and a parameter…
    for source in [
        "from std.memory.alloc import unsafe_alloc\n\ndef main():\n    var p: Pointer[Int, MutUntrackedOrigin] = unsafe_alloc[Int](1)\n    var q: Pointer[Int] = p\n    q.unsafe_free()\n",
        "struct S:\n    var data: Pointer[Int]\n",
        "def f(p: Pointer[Int]) -> Int:\n    return p[]\n",
    ] {
        assert!(
            matches!(err_std(source), TypeError::CannotInferParam { ref name, ref param } if name == "Pointer" && param == "origin"),
            "{source}"
        );
    }
    // …while an expression `Pointer[Int]` is the partial application its
    // initializer completes.
    ok_std("def main():\n    var x = 1\n    var p = Pointer[Int](to=x)\n    print(p[])\n");
    // `Pointer(to=x)` is the current spelling of the place-pointer constructor.
    ok("def main():\n    var x = 42\n    var p = Pointer(to=x)\n    print(p[0])\n");
    // The prelude's mutability-fixing aliases accept a matching origin
    // argument, and a mutable one where the alias's `ImmOrigin` binder
    // converts it, as the pin does…
    ok_std(
        "struct MutView:\n    var ptr: MutPointer[Int, MutUntrackedOrigin]\n\nstruct ImmView:\n    var ptr: ImmPointer[Int, ImmUntrackedOrigin]\n\nstruct Converted:\n    var ptr: ImmPointer[Int, MutUntrackedOrigin]\n",
    );
    // …and reject an immutable one where the binder is `MutOrigin`.
    assert!(matches!(
        err_std("struct Bad:\n    var ptr: MutPointer[Int, ImmUntrackedOrigin]\n"),
        TypeError::ParamListConversion { .. }
    ));
}

#[test]
fn empty_subscript_dereferences_a_pointer() {
    // `p[]` reads and writes the pointee at offset 0, on heap and place
    // origins alike.
    ok_std(
        "from std.memory.alloc import unsafe_alloc\n\ndef main():\n    var p = unsafe_alloc[Int](1)\n    p[] = 41\n    p[] += 1\n    print(p[])\n    p.unsafe_free()\n",
    );
    ok_std("def main():\n    var x = 42\n    var p = Pointer(to=x)\n    print(p[])\n    p[] = 7\n");
    // A receiver with no index-free `__getitem__` rejects the dereference
    // spelling, as the pin's overload set does…
    assert!(matches!(
        err_std("def main():\n    var xs: List[Int] = [1]\n    print(xs[])\n"),
        TypeError::BadCall { func, .. } if func == "__getitem__"
    ));
    // …and `p[None]` is an ordinary (rejected) index, not a dereference.
    assert!(matches!(
        err_std(
            "from std.memory.alloc import unsafe_alloc\n\ndef main():\n    var p = unsafe_alloc[Int](1)\n    print(p[None])\n"
        ),
        TypeError::BadCall { func, .. } if func == "__getitem__"
    ));
    // The dereference store still requires mutable provenance.
    assert!(matches!(
        err_std(
            "def f(x: Int):\n    var p = Pointer(to=x)\n    p[] = 1\n\ndef main():\n    f(3)\n"
        ),
        TypeError::ImmutableBinding(_)
    ));
}

#[test]
fn bare_placeholder_pointer_parameter_infers_its_origin_per_call() {
    // A bare `Pointer[T, _]` parameter's origin (and so its `mut`) is an
    // infer-only binder each call binds, so its body reads through it and
    // reads its parameters but cannot prove the capability a write or a
    // mutable-demanding forward needs; outside parameter position the
    // placeholder is not concrete.
    ok(
        "def peek(p: Pointer[Int, _]) -> Int:\n    return p[unsafe_offset=0]\n\ndef via(p: Pointer[Int, _]) -> Int:\n    return peek(p)\n\ndef main():\n    var x = 4\n    print(via(Pointer(to=x)))\n",
    );
    ok(
        "def g(p: Pointer) -> Bool:\n    return p.mut\n\ndef main():\n    var x = 4\n    print(g(Pointer(to=x)))\n",
    );
    assert!(matches!(
        err(
            "def bump(p: Pointer[Int, _]):\n    p[unsafe_offset=0] = 2\n\ndef main():\n    print(1)\n"
        ),
        TypeError::ImmutableBinding(_)
    ));
    assert!(matches!(
        err(
            "def w(q: MutPointer[Int, _]):\n    q[unsafe_offset=0] = 3\n\ndef via(p: Pointer[Int, _]):\n    w(p)\n\ndef main():\n    print(1)\n"
        ),
        TypeError::TypeMismatch { .. }
    ));
    assert!(matches!(
        err("def f(p: Pointer[Int, _]) -> Pointer[Int, _]:\n    return p\n\ndef main():\n    print(1)\n"),
        TypeError::Unsupported(message) if message.contains("not concrete outside parameter position")
    ));
}

#[test]
fn untracked_immutable_pointer_rejects_writes() {
    // Reads through an immutable untracked pointer stay ordinary…
    ok(
        "def f(p: ImmPointer[Int, ImmUntrackedOrigin]):\n    print(p[0])\n\ndef main():\n    print(1)\n",
    );
    // …but writes require mutable provenance, exactly like place origins
    // (through a `var` binding so binding mutability doesn't reject first).
    assert!(matches!(
        err(
            "def f(p: ImmPointer[Int, ImmUntrackedOrigin]):\n    var q = p\n    q[0] = 1\n\ndef main():\n    print(1)\n"
        ),
        TypeError::ImmutableBinding(_)
    ));
    assert!(matches!(
        err(
            "def f(p: Pointer[Int, ImmStaticOrigin]):\n    var q = p\n    q[0] = 1\n\ndef main():\n    print(1)\n"
        ),
        TypeError::ImmutableBinding(_)
    ));
}

#[test]
fn unsafe_pointer_method_vocabulary_typechecks() {
    // The public unsafe_* vocabulary round-trips on a heap pointer, chaining
    // through unsafe_offset receivers.
    ok(
        "from std.memory.alloc import unsafe_alloc\n\ndef main():\n    var p = unsafe_alloc[Int](3)\n    p.unsafe_write(1)\n    p.unsafe_offset(1).unsafe_write(2)\n    print(p[])\n    var taken = p.unsafe_offset(1).unsafe_take_pointee()\n    print(taken)\n    p.unsafe_deinit_pointee()\n    p.unsafe_free()\n",
    );
    // `copy=` leaves the source usable; a mutable place origin writes through.
    ok(
        "from std.memory.alloc import unsafe_alloc\n\ndef main():\n    var p = unsafe_alloc[Int](1)\n    var x = 3\n    p.unsafe_write(copy=x)\n    print(x, p[])\n    p.unsafe_free()\n",
    );
    ok(
        "def main():\n    var x = 1\n    var q = Pointer(to=x)\n    q.unsafe_write(9)\n    print(x)\n",
    );
    // An offset of an origin-bearing pointer is the declared body's, as at
    // the pin.
    ok_std(
        "def main():\n    var x = 1\n    var p = Pointer(to=x)\n    var q = p.unsafe_offset(1)\n",
    );
    // A take through an origin-bearing pointer is the declared body's, as
    // at the pin.
    ok_std(
        "def main():\n    var x = 1\n    var p = Pointer(to=x)\n    var v = p.unsafe_take_pointee()\n",
    );
    // Writes require mutable provenance: the declared `where Self.mut`.
    assert!(matches!(
        err_std(
            "def f(x: Int):\n    var p = Pointer(to=x)\n    p.unsafe_write(1)\n\ndef main():\n    f(3)\n"
        ),
        TypeError::BadCall { reason, .. } if reason.starts_with("violated constraint")
    ));
    // `unsafe_deinit_pointee` requires a Deinitable element, and
    // `unsafe_write(copy=…)` a Copyable one (a linear struct is neither):
    // each declared `where` clause is violated.
    // The element is spelled through a generic application because a bare
    // user-struct name in a bracket parameter list parses as runtime indexing.
    assert!(matches!(
        err_std(
            "from std.memory.alloc import unsafe_alloc\n\n@explicit_destroy(\"finish it\")\nstruct Linear[T: AnyType](Movable, Deinitable where False):\n    var token: Int\n    def __init__(out self):\n        self.token = 1\n    def finish(deinit self):\n        pass\n\ndef main():\n    var p = unsafe_alloc[Linear[Int]](1)\n    p.unsafe_deinit_pointee()\n",
        ),
        TypeError::BadCall { func, reason } if func == "unsafe_deinit_pointee"
            && reason.starts_with("violated constraint")
    ));
    assert!(matches!(
        err_std(
            "from std.memory.alloc import unsafe_alloc\n\n@explicit_destroy(\"finish it\")\nstruct Linear[T: AnyType](Movable, Deinitable where False):\n    var token: Int\n    def __init__(out self):\n        self.token = 1\n    def finish(deinit self):\n        pass\n\ndef main():\n    var p = unsafe_alloc[Linear[Int]](1)\n    var v = Linear[Int]()\n    p.unsafe_write(copy=v)\n    v^.finish()\n    p.unsafe_free()\n",
        ),
        TypeError::BadCall { func, reason } if func == "unsafe_write"
            && reason.starts_with("violated constraint")
    ));
    // `unsafe_free` of a place pointer compiles, as at the pin, whose run
    // crashes; the VM traps it.
    ok("def main():\n    var x = 1\n    var p = Pointer(to=x)\n    p.unsafe_free()\n");
}

#[test]
fn pointer_keyword_subscript_reads() {
    // `ptr[unsafe_offset=i]` is the keyword spelling of indexed dereference.
    ok_std(
        "from std.memory.alloc import unsafe_alloc\n\ndef main():\n    var p = unsafe_alloc[Int](2)\n    p.unsafe_write(1)\n    p.unsafe_offset(1).unsafe_write(2)\n    print(p[unsafe_offset=1])\n    p.unsafe_free()\n",
    );
    // A place-origin pointer takes any offset, as the pin's declared
    // `__getitem__` does; reading past the place is undefined.
    ok_std(
        "def main():\n    var x = 1\n    var q = Pointer(to=x)\n    print(q[unsafe_offset=0])\n",
    );
    ok_std(
        "def main():\n    var x = 1\n    var q = Pointer(to=x)\n    var r = q[unsafe_offset=1]\n",
    );
    // The positional subscript's parameter is `offset`, as at the pin.
    ok_std(
        "from std.memory.alloc import unsafe_alloc\n\ndef main():\n    var p = unsafe_alloc[Int](1)\n    var r = p[offset=0]\n",
    );
    // The keyword spelling is a place: it stores, compound-assigns,
    // binds a `ref`, and writes through a pointer parameter (a pointer is a
    // value; the write needs the origin's mutable capability, not a mutable
    // binding).
    ok_std(
        "from std.memory.alloc import unsafe_alloc\n\ndef bump(p: MutPointer[Int, _]):\n    p[unsafe_offset=0] += 1\n\ndef main():\n    var p = unsafe_alloc[Int](1)\n    p[unsafe_offset=0] = 1\n    p[unsafe_offset=0] += 1\n    ref r = p[unsafe_offset=0]\n    r = 2\n    bump(p)\n    p.unsafe_free()\n",
    );
    // A write through an immutable-origin pointer still rejects.
    assert!(matches!(
        err_std("def f(x: Int):\n    var q = Pointer(to=x)\n    q[unsafe_offset=0] = 1\n"),
        TypeError::ImmutableBinding(_)
    ));
}

#[test]
fn retired_pointer_storage_method_spellings_stay_gone() {
    // The former compiler-private raw-slot spellings were replaced by
    // unsafe_offset(i).unsafe_take_pointee()/unsafe_deinit_pointee().
    for method in ["take", "destroy"] {
        let source = format!(
            "from std.memory.alloc import unsafe_alloc\n\ndef main():\n    var p = unsafe_alloc[Int](1)\n    p[0] = 7\n    var result = p.{method}(0)\n"
        );
        assert!(
            matches!(err_std(&source), TypeError::NoSuchMethod { method: ref found, .. } if found == method),
            "source unexpectedly acquired Pointer.{method}"
        );
    }
    // The pre-rename dangling spelling rejects with the rename hint.
    assert!(matches!(
        err("def main():\n    var p = Pointer[Int].dangling()\n"),
        TypeError::Unsupported(message) if message.contains("unsafe_dangling")
    ));
    // The partial application `Pointer[Int, _]` cannot infer the parent
    // struct's parameters for `unsafe_dangling`, which a full bracket binds.
    assert!(matches!(
        err_std("def main():\n    var p = Pointer[Int].unsafe_dangling()\n"),
        TypeError::BadCall { reason, .. } if reason.contains("failed to infer parameter 'mut'")
    ));
    ok_std(
        "def main():\n    var p = Pointer[Int, MutUntrackedOrigin].unsafe_dangling()\n    print(1)\n",
    );
}

#[test]
fn copyinit_makes_type_copyable_and_checks_di() {
    // Defining `__copyinit__` makes a struct Copyable: an explicit copy is
    // allowed, while the implicit `var q = p` still needs `ImplicitlyCopyable`.
    ok(
        "struct P:\n    var a: Int\n    def __init__(out self):\n        self.a = 1\n    def __copyinit__(out self, e: P):\n        self.a = e.a\n\ndef main():\n    var p: P = P()\n    var q: P = P(copy: p)\n    print(q.a)\n",
    );
    assert!(matches!(
        err(
            "struct P:\n    var a: Int\n    def __init__(out self):\n        self.a = 1\n    def __copyinit__(out self, e: P):\n        self.a = e.a\n\ndef main():\n    var p: P = P()\n    var q: P = p\n    print(q.a)\n"
        ),
        TypeError::ImplicitCopy {
            transferable: true,
            copyable: true,
            ..
        }
    ));
    // Current Mojo spells the copy constructor as an `__init__` overload with a
    // keyword-only `copy: Self`; mojito registers that as the lifecycle copy
    // initializer internally.
    ok(
        "struct Q:\n    var a: Int\n    def __init__(out self):\n        self.a = 1\n    def __init__(out self, *, copy: Self):\n        self.a = copy.a\n\ndef main():\n    var p: Q = Q()\n    var q: Q = Q(copy: p)\n    print(q.a)\n",
    );
    // A struct without `__copyinit__`/Copyable is move-only: `var q = p` is rejected.
    assert!(matches!(
        err(
            "struct P:\n    var a: Int\n    def __init__(out self):\n        self.a = 1\n\ndef main():\n    var p: P = P()\n    var q: P = p\n"
        ),
        TypeError::NonCopyable { .. }
    ));
}

#[test]
fn generic_hand_written_init() {
    // A hand-written `__init__` on a *generic* struct: the type parameter is solved
    // by unifying the constructor's parameters against the arguments (inferred), or
    // supplied explicitly (`Box[Int](5)`).
    ok(
        "struct Box[T: Copyable & Movable & Deinitable]:\n    var v: Self.T\n    def __init__(out self, v: Self.T):\n        self.v = v.copy()\n    def get(self) -> Self.T:\n        return self.v.copy()\n\ndef main():\n    var a: Box[Int] = Box(5)\n    var b: Box[Int] = Box[Int](6)\n    print(a.get(), b.get())\n",
    );
    // A Pointer field of the type parameter, allocated with `Self.T`.
    ok(
        "from std.memory.alloc import unsafe_alloc\n\nstruct Buf[T: Copyable & Movable]:\n    var data: Pointer[Self.T, MutUntrackedOrigin]\n    def __init__(out self):\n        self.data = unsafe_alloc[Self.T](4)\n    def set0(mut self, v: Self.T):\n        self.data[0] = v.copy()\n    def get0(self) -> Self.T:\n        return self.data[0].copy()\n\ndef main():\n    var b: Buf[Int] = Buf[Int]()\n    b.set0(9)\n    print(b.get0())\n",
    );
    // A wrong-typed constructor argument is still rejected (solved T = Int here).
    assert!(matches!(
        err(
            "struct Box[T: Copyable & Movable & Deinitable]:\n    var v: Self.T\n    def __init__(out self, v: Self.T):\n        self.v = v.copy()\n\ndef main():\n    var a: Box[Int] = Box[Int](\"no\")\n"
        ),
        TypeError::TypeMismatch { .. }
    ));
}

#[test]
fn comparable_bound_permits_ordering() {
    // `<`/`<=`/`>`/`>=` between equal opaque type parameters type-check when the
    // parameter is bounded by `Comparable` (Phase 4).
    ok_std("def less[T: Comparable](a: T, b: T) -> Bool:\n    return a < b\n");
    ok_std(
        "def ordered[T: Comparable](a: T, b: T) -> Bool:\n    return a < b and a <= b and a > b and a >= b\n",
    );
    // `Comparable` implies equality-capable in mojito (as in current Mojo).
    ok_std("def eq[T: Comparable](a: T, b: T) -> Bool:\n    return a == b\n");
}

#[test]
fn equatable_bound_does_not_permit_ordering() {
    // A plain `T: Equatable` grants `==`/`!=` but *not* ordering — `<` on such a
    // `T` is a `BadOperator` (Phase 4).
    ok_std("def eq[T: Equatable](a: T, b: T) -> Bool:\n    return a == b\n");
    assert!(matches!(
        err_std("def less[T: Equatable](a: T, b: T) -> Bool:\n    return a < b\n"),
        TypeError::BadOperator { .. }
    ));
}

#[test]
fn sized_bound_permits_len() {
    // `len(x)` on an opaque type parameter type-checks when the parameter
    // conforms to the bundled `Sized` or `SizedRaising`, directly or through
    // a refining trait, and its declared `__len__` resolves through the bound.
    ok_std("def is_empty[T: Sized](x: T) -> Bool:\n    return len(x) == 0\n");
    ok_std("def sz[T: Sized](x: T) -> Int:\n    return x.__len__()\n");
    ok_std("def szr[T: SizedRaising](x: T) raises -> Int:\n    return len(x)\n");
    ok_std(
        "trait Measured(Sized):\n    pass\n\ndef sm[T: Measured](x: T) -> Int:\n    return len(x)\n",
    );
}

#[test]
fn any_type_bound_does_not_permit_len() {
    // A plain `T: AnyType` promises no length — `len(x)` on it is a type error
    // (Phase 5 stop point: `Sized` enables container helpers, `AnyType` does not).
    assert!(matches!(
        err("def is_empty[T: AnyType](x: T) -> Bool:\n    return len(x) == 0\n"),
        TypeError::BadCall { func, .. } if func == "len"
    ));
}

#[test]
fn existential_result_closes_over_the_argument_type() {
    // A result naming a `Some[Trait]` parameter's type is upstream's
    // anonymous binder, which each call binds to its argument's type, so
    // `type_of(s).IteratorOwnedType` over a `List[Int]` yields `Int`.
    const OWN: &str = "def own(var s: Some[IterableOwned]) -> type_of(s).IteratorOwnedType:\n    return s^.__iter__()\n\n";
    ok_std(&format!(
        "{OWN}def first() raises -> Int:\n    var it = own(List[Int]())\n    return next(it)\n"
    ));
    assert!(matches!(
        err_std(&format!(
            "{OWN}def first() raises -> String:\n    var it = own(List[Int]())\n    return next(it)\n"
        )),
        TypeError::TypeMismatch { .. }
    ));
}

#[test]
fn hashable_bound_permits_hasher_contribution() {
    // `x.__hash__(hasher)` type-checks on an opaque `K: Hashable` and on
    // concrete hashable built-ins (not `StringLiteral`, which is not
    // `Hashable` at the pin): the value contributes to a caller-owned
    // `Hasher` (current Mojo's protocol), so a key struct can feed its fields.
    ok_std(
        "from std.hash import Hasher\n\ndef h[K: Hashable](k: K, mut hasher: Some[Hasher]):\n    k.__hash__(hasher)\n",
    );
    ok_std(
        "from std.hash import Hasher\n\ndef hi(n: Int, mut hasher: Some[Hasher]):\n    n.__hash__(hasher)\n",
    );
    ok_std(
        "from std.hash import Hasher\n\ndef hs(s: String, mut hasher: Some[Hasher]):\n    s.__hash__(hasher)\n",
    );
    ok_std(
        "from std.hash import Hasher\n\ndef hf(x: Float64, mut hasher: Some[Hasher]):\n    x.__hash__(hasher)\n",
    );
    // The retired value-returning shape is no longer part of the protocol.
    assert!(matches!(
        err_std("def h[K: Hashable](k: K) -> UInt:\n    return k.__hash__()\n"),
        TypeError::BadCall { .. }
    ));
}

#[test]
fn hashable_conformance_requires_the_hasher_protocol() {
    // A conformer whose `__hash__` takes something other than a hasher does
    // not witness the bundled trait's requirement.
    let error = err_std(
        "struct Old(Hashable):\n    var id: Int\n    def __init__(out self, id: Int):\n        self.id = id\n    def __hash__(self, mut hasher: Int):\n        pass\n",
    );
    assert!(
        matches!(&error, TypeError::TraitMethodMismatch { method, .. } if method == "__hash__"),
        "got {error}"
    );
    // Both accepted spellings conform.
    ok_std(
        "from std.hash import Hasher\n\nstruct Sugar(Hashable):\n    var id: Int\n    def __init__(out self, id: Int):\n        self.id = id\n    def __hash__(self, mut hasher: Some[Hasher]):\n        hasher.update(self.id)\n",
    );
    ok_std(
        "from std.hash import Hasher\n\nstruct Generic(Hashable):\n    var id: Int\n    def __init__(out self, id: Int):\n        self.id = id\n    def __hash__[H: Hasher](self, mut hasher: H):\n        hasher.update(self.id)\n",
    );
}

#[test]
fn consuming_receiver_of_a_type_parameter_needs_no_movable_bound() {
    // A `var self` requirement called through a bound takes the value where
    // it lies, so the bound need not prove `Movable`, as at the pin.
    ok_std(
        "trait Fin:\n    def finish(var self) -> Int:\n        ...\n\ndef f[T: Fin](var t: T) -> Int:\n    return t^.finish()\n",
    );
}

#[test]
fn vector_argument_infers_dtype_and_simd_length_binders() {
    // A vector argument solves a `DType` binder and a `SIMDLength` width
    // binder together, a native scalar as a width-one vector, and a caller's
    // open `SIMD[dt, n]` forwards its own slots; `SIMD[_, _]` stands for
    // exactly those two infer-only binders.
    ok_std(
        "def lanes[dt: DType, w: SIMDLength](v: SIMD[dt, w]) -> Int:\n    return w\n\ndef main():\n    var a = lanes(SIMD[DType.int32, 4](1, 2, 3, 4))\n    var b = lanes(Float64(2.5))\n",
    );
    ok_std(
        "def lanes[dt: DType, w: SIMDLength](v: SIMD[dt, w]) -> Int:\n    return w\n\ndef forward[dt: DType, n: Int](v: SIMD[dt, n]) -> Int:\n    return lanes(v)\n",
    );
    check_with_std(
        "def bits(v: SIMD[_, _]) -> Int:\n    return v.length\n\ndef main():\n    var a = bits(SIMD[DType.uint8, 8](1))\n",
    )
    .expect("the wildcard spelling desugars to the inferred binders");
}

#[test]
fn unbound_struct_parameters_of_an_argument_are_inferred() {
    // Upstream's automatic parameterization: a bare struct, a `_`, and a
    // `...` each leave parameters the callee infers from the argument.
    ok_std(
        "def f(x: List) -> Int:\n    return len(x)\n\ndef g(x: List[_]) -> Int:\n    return len(x)\n\ndef h(x: SIMD[DType.int32, ...]) -> Int:\n    return len(x)\n\ndef main():\n    var a = f([1, 2]) + g([\"a\"]) + h(SIMD[DType.int32, 2](1))\n",
    );
}

#[test]
fn partially_bound_argument_type_keeps_its_bound_parameters() {
    // A `_` frees only its own slot: the bound element type still has to
    // match, and a keyword application that names no hole leaves an
    // omitted positional parameter for the call to infer, which it cannot.
    assert!(matches!(
        err_std(
            "def g(x: SIMD[DType.int32, _]) -> Int:\n    return len(x)\n\ndef main():\n    var a = g(SIMD[DType.float32, 2](1))\n"
        ),
        TypeError::TypeMismatch { .. }
    ));
    assert!(matches!(
        err("@fieldwise_init\nstruct Pair[A: Copyable & Deinitable, n: Int](Copyable):\n    var a: Self.A\n\ndef k(x: Pair[n=3]) -> Int:\n    return 1\n\ndef main():\n    var a = k(Pair[Int, 3](1))\n"),
        TypeError::CannotInferTypeParam { param, .. } if param == "A"
    ));
}

#[test]
fn int_width_binder_is_not_inferred_from_a_vector() {
    // SIMD's width parameter is a `SIMDLength`: an `Int` binder in the slot
    // is a conversion the pin leaves unresolved.
    assert!(matches!(
        err_std("def lanes[dt: DType, n: Int](v: SIMD[dt, n]) -> Int:\n    return n\n\ndef main():\n    var a = lanes(SIMD[DType.int32, 4](1, 2, 3, 4))\n"),
        TypeError::CannotInferTypeParam { param, .. } if param == "n"
    ));
}

#[test]
fn copyable_bound_permits_copy() {
    // Current Mojo's `Copyable` trait carries a default `copy(self) -> Self`,
    // so `x.copy()` type-checks on an opaque `T: Copyable` (elaboration
    // synthesizes the concrete method on every conforming struct).
    ok("def dup[T: Copyable](x: T) -> T:\n    var c = x.copy()\n    return c^\n");
}

#[test]
fn unbounded_parameter_does_not_permit_copy() {
    assert!(matches!(
        err("def dup[T: Movable](x: T) -> T:\n    var c = x.copy()\n    return c^\n"),
        TypeError::NoSuchMethod { .. }
    ));
}

#[test]
fn hashable_bound_does_not_permit_equality() {
    // Design decision: `Hashable` does *not* imply `Equatable` — `==` on a
    // `K: Hashable` (without an `Equatable` bound) is a `BadOperator` (Phase 6).
    assert!(matches!(
        err_std("def eq[K: Hashable](a: K, b: K) -> Bool:\n    return a == b\n"),
        TypeError::BadOperator { .. }
    ));
    // Naming both bounds restores equality (a hash-backed key's typical bound).
    ok_std("def eq[K: Hashable & Equatable](a: K, b: K) -> Bool:\n    return a == b\n");
}

#[test]
fn any_type_bound_does_not_permit_hash() {
    // A plain `T: AnyType` promises no hash — `x.__hash__(hasher)` on it is
    // rejected.
    assert!(matches!(
        err_std(
            "from std.hash import Hasher\n\ndef h[T: AnyType](x: T, mut hasher: Some[Hasher]):\n    x.__hash__(hasher)\n"
        ),
        TypeError::NoSuchMethod { .. }
    ));
}

#[test]
fn numeric_operation_traits_permit_their_operation() {
    // Phase 7: a numeric-operation bound enables the matching builtin/operator on
    // an opaque `T`, returning the operation's result type.
    ok_std("def absolute[T: Absable](x: T) -> T:\n    return abs(x)\n");
    ok_std("def rounded[T: Roundable](x: T) -> T:\n    return round(x)\n");
    // Upstream removed `Powable`: `**` over a bound reaches a user trait's
    // `__pow__`.
    ok_std(
        "trait Pow:\n    def __pow__(self, exp: Self) -> Self:\n        ...\n\ndef powit[T: Pow](x: T, y: T) -> T:\n    return x ** y\n",
    );
    ok_std("def to_int[T: Intable](x: T) -> Int:\n    return Int(x)\n");
    ok_std("def to_flt[T: Floatable](x: T) -> Float64:\n    return Float64(x)\n");
    // `Boolable` -> `Bool(x)`, and `DivModable` -> the prelude's library
    // `divmod(a, b)`, plus the `std.math` rounding requirements on their bounds.
    ok_std("def to_bool[T: Boolable](x: T) -> Bool:\n    return Bool(x)\n");
    ok_std(
        "from std.math import DivModable\n\ndef dm[T: DivModable](a: T, b: T) -> Tuple[T, T]:\n    return divmod(a, b)\n",
    );
    ok_std(
        "from std.math import Floorable\n\ndef flr[T: Floorable](x: T) -> T:\n    return x.__floor__()\n",
    );
    ok_std(
        "from std.math import Ceilable\n\ndef cl[T: Ceilable](x: T) -> T:\n    return x.__ceil__()\n",
    );
    ok_std(
        "from std.math import Truncable\n\ndef tr[T: Truncable](x: T) -> T:\n    return x.__trunc__()\n",
    );
    ok_std(
        "from std.math import CeilDivable\n\ndef cd[T: CeilDivable](a: T, b: T) -> T:\n    return a.__ceildiv__(b)\n",
    );
    // Concrete numerics also convert/divmod directly.
    ok("def main():\n    print(Bool(0), divmod(7, 2)[0])\n");
}

#[test]
fn any_type_bound_does_not_permit_numeric_operations() {
    // A plain `T: AnyType` grants none of the numeric operations.
    assert!(matches!(
        err_std("def absolute[T: AnyType](x: T) -> T:\n    return abs(x)\n"),
        TypeError::TraitNotSatisfied { .. }
    ));
    assert!(matches!(
        err_std("def rounded[T: AnyType](x: T) -> T:\n    return round(x)\n"),
        TypeError::TraitNotSatisfied { .. }
    ));
    assert!(matches!(
        err_std("def powit[T: AnyType](x: T, y: T) -> T:\n    return x ** y\n"),
        TypeError::BadOperator { .. }
    ));
    assert!(matches!(
        err_std("def to_int[T: AnyType](x: T) -> Int:\n    return Int(x)\n"),
        TypeError::BadCall { .. }
    ));
    // A bound also does not grant an *unrelated* operation: `Absable` gives `abs`
    // but not `**`.
    assert!(matches!(
        err_std("def powit[T: Absable](x: T, y: T) -> T:\n    return x ** y\n"),
        TypeError::BadOperator { .. }
    ));
    // `Bool(x)`/`divmod` and the rounding dunders are likewise gated.
    assert!(matches!(
        err_std("def to_bool[T: AnyType](x: T) -> Bool:\n    return Bool(x)\n"),
        TypeError::BadCall { func, .. } if func == "Bool"
    ));
    assert!(matches!(
        err_std("def dm[T: AnyType](a: T, b: T) -> Tuple[T, T]:\n    return divmod(a, b)\n"),
        TypeError::TraitNotSatisfied { .. }
    ));
    assert!(matches!(
        err_std("def flr[T: AnyType](x: T) -> T:\n    return x.__floor__()\n"),
        TypeError::NoSuchMethod { .. }
    ));
    // `Floorable` grants `__floor__` but not `__ceildiv__`.
    assert!(matches!(
        err_std(
            "from std.math import Floorable\n\ndef cd[T: Floorable](a: T, b: T) -> T:\n    return a.__ceildiv__(b)\n"
        ),
        TypeError::NoSuchMethod { .. }
    ));
}

#[test]
fn simd_declares_roundable() {
    // `SIMD` lists `Roundable` with its two `__round__` members, so every
    // scalar and vector binds the bound, as does the library `round`.
    ok_std(
        "def r[T: Roundable](x: T) -> T:\n    return x.__round__(1)\n\ndef main():\n    print(r(Float32(2.5)), r(SIMD[DType.float64, 2](0.4, 1.6)))\n    print(round(SIMD[DType.float32, 4](1.5, 2.5, -0.5, 3.7)), round(Int8(3), -1))\n",
    );
    assert!(matches!(
        check_with_std(
            "@fieldwise_init\nstruct S(ImplicitlyCopyable):\n    var v: Int\n\n    def __round__(self) -> Self:\n        return self\n\n    def __round__(self, ndigits: Int) -> Self:\n        return self\n\ndef main():\n    print(round(S(3)).v)\n"
        ),
        Err(TypeError::TraitNotSatisfied { .. })
    ));
}

#[test]
fn bool_members_and_conformances_are_its_declaration() {
    // `Bool` is upstream's `std.builtin.bool` struct: `MIN` types as a
    // `Bool`, and `Hashable` and `Intable` bind through the traits the
    // declaration lists rather than a compiler model.
    ok_std(
        "def h[T: Hashable & Intable](t: T) -> Int:\n    return t.__int__()\n\ndef main():\n    var b: Bool = Bool.min\n    print(b, h(Bool.max), Bool.__int__(True))\n",
    );
    assert!(matches!(
        check_with_std("def main():\n    var i: Int = Bool.min\n"),
        Err(TypeError::TypeMismatch { .. })
    ));
}

#[test]
fn scalar_operation_traits_are_not_declared() {
    // The pin's library declares no `Addable` and kin, nor `Representable`:
    // a bound or a conformance naming one is an unknown declaration.
    for name in [
        "Addable",
        "Subtractable",
        "Multipliable",
        "Divisible",
        "FloorDivisible",
        "Modable",
        "ShiftLeftable",
        "ShiftRightable",
        "Andable",
        "Orable",
        "Xorable",
        "Negatable",
        "Representable",
    ] {
        assert_eq!(
            err(&format!(
                "def g[T: {name}](a: T):\n    pass\n\ndef main():\n    g(1)\n"
            )),
            TypeError::UnknownTrait(name.into())
        );
    }
    assert_eq!(
        check_source("struct Bad(Addable):\n    pass\n"),
        Err(TypeError::UnknownTrait("Addable".into()))
    );
}

#[test]
fn boolable_bound_not_type_checks() {
    ok_std("def f[T: Boolable](x: T) -> Bool:\n    return not x\n\ndef main():\n    print(f(0))\n");
}

#[test]
fn user_struct_prefix_operators_type_check() {
    ok_std(
        "@fieldwise_init\nstruct V:\n    var n: Int\n    def __neg__(self) -> V:\n        return V(-self.n)\n\ndef main():\n    var a = V(3)\n    print((-a).n)\n",
    );
    ok_std(
        "@fieldwise_init\nstruct Flag:\n    var on: Bool\n    def __bool__(self) -> Bool:\n        return self.on\n\ndef main():\n    var f = Flag(False)\n    if not f:\n        print(\"off\")\n",
    );
}

#[test]
fn concrete_conversions_and_abs_route_through_dunders() {
    // A concrete struct declaring the conversion/abs traits type-checks the
    // builtins.
    ok_std(
        "@fieldwise_init\nstruct M(Absable, Intable):\n    var n: Int\n    def __int__(self) -> Int:\n        return self.n\n    def __abs__(self) -> M:\n        return M(self.n)\n\ndef main():\n    print(Int(M(1)))\n    print(abs(M(2)).n)\n",
    );
    // `abs(x)` is upstream's `abs[T: Absable]`: an `__abs__` alone is no
    // declaration.
    assert!(matches!(
        err_std(
            "@fieldwise_init\nstruct M(Copyable):\n    var n: Int\n    def __abs__(self) -> M:\n        return M(self.n)\n\ndef main():\n    print(abs(M(2)).n)\n"
        ),
        TypeError::TraitNotSatisfied { .. }
    ));
    // `Int(x)` is upstream's `__init__[T: Intable]`: a `__int__` alone is no
    // declaration, so no initializer overload matches.
    assert!(matches!(
        err_std(
            "@fieldwise_init\nstruct M:\n    var n: Int\n    def __int__(self) -> Int:\n        return self.n\n\ndef main():\n    print(Int(M(1)))\n"
        ),
        TypeError::BadCall { .. }
    ));
    // A struct lacking the dunder is still rejected.
    assert!(matches!(
        err_std(
            "@fieldwise_init\nstruct P:\n    var n: Int\n\ndef main():\n    print(Int(P(1)))\n"
        ),
        TypeError::BadCall { .. }
    ));
}

#[test]
fn conditional_iterable_conformance_proves_its_associated_iterator_contract() {
    ok(
        "trait IteratorContract:\n    comptime Element: Movable\n    def next(self) -> Self.Element: ...\n\ntrait IterableContract:\n    comptime Element: Movable\n    comptime Iter: IteratorContract\n    def iter(self) -> Self.Iter: ...\n\n@fieldwise_init\nstruct Cursor[T: Movable & Deinitable](IteratorContract where conforms_to(T, Copyable)):\n    comptime Element = Self.T\n    var value: Self.T\n    def next(self) -> Self.T where conforms_to(Self.T, Copyable):\n        return self.value.copy()\n\n@fieldwise_init\nstruct Container[T: Movable & Deinitable](IterableContract where conforms_to(T, Copyable)):\n    comptime Element = Self.T\n    comptime Iter = Cursor[Self.T]\n    var value: Self.T\n    def iter(self) -> Cursor[Self.T] where conforms_to(Self.T, Copyable):\n        return Cursor[Self.T](self.value.copy())\n",
    );
}

#[test]
fn unrelated_conditional_conformance_does_not_prove_an_iterator_contract() {
    let error = err_std(
        "trait IteratorContract:\n    comptime Element: Movable\n    def next(self) -> Self.Element: ...\n\ntrait IterableContract:\n    comptime Element: Movable\n    comptime Iter: IteratorContract\n    def iter(self) -> Self.Iter: ...\n\n@fieldwise_init\nstruct Cursor[T: Movable & Deinitable](IteratorContract where conforms_to(T, Copyable)):\n    comptime Element = Self.T\n    var value: Self.T\n    def next(self) -> Self.T where conforms_to(Self.T, Copyable):\n        return self.value.copy()\n\n@fieldwise_init\nstruct BadContainer[T: Movable & Deinitable](IterableContract where conforms_to(T, Equatable)):\n    comptime Element = Self.T\n    comptime Iter = Cursor[Self.T]\n    var value: Self.T\n    def iter(self) -> Cursor[Self.T] where conforms_to(Self.T, Equatable):\n        return self.iter()\n",
    );
    assert!(
        matches!(
            &error,
            TypeError::TraitComptimeMemberMismatch { .. }
                | TypeError::TraitMethodMismatch { .. }
                | TypeError::TraitNotSatisfied { .. }
        ),
        "got {error:?}"
    );
}

#[test]
fn self_origin_resolves_a_parameterized_associated_member_on_a_conformer() {
    // A trait method returning `Self.IterType[origin_of(self)]` has no bound
    // `self` in its abstract signature; the origin argument is the symbolic
    // self-origin. A conforming struct's member (`= Bag`) then resolves the
    // requirement concretely (the origin erases), so a concrete `-> Bag`
    // implementation satisfies it.
    ok(
        "trait HasIter:\n    comptime IterType[mut: Bool, //, origin: Origin[mut=mut]]: AnyType\n    def make(ref self) -> Self.IterType[origin_of(self)]: ...\n\n@fieldwise_init\nstruct Bag(Copyable, Movable):\n    var n: Int\n\n@fieldwise_init\nstruct Holder(HasIter):\n    comptime IterType[mut: Bool, //, origin: Origin[mut=mut]] = Bag\n    var v: Int\n    def make(ref self) -> Bag:\n        return Bag(self.v)\n",
    );
}

#[test]
fn self_origin_requirement_resolves_concretely_and_rejects_a_mismatch() {
    // The resolved requirement is exactly the conformer's member (`Bag`), so a
    // method returning a different type fails conformance — proving the
    // application resolved concretely rather than staying unconstrained.
    let error = err(
        "trait HasIter:\n    comptime IterType[mut: Bool, //, origin: Origin[mut=mut]]: AnyType\n    def make(ref self) -> Self.IterType[origin_of(self)]: ...\n\n@fieldwise_init\nstruct Bag(Copyable, Movable):\n    var n: Int\n\n@fieldwise_init\nstruct Other(Copyable, Movable):\n    var n: Int\n\n@fieldwise_init\nstruct Holder(HasIter):\n    comptime IterType[mut: Bool, //, origin: Origin[mut=mut]] = Bag\n    var v: Int\n    def make(ref self) -> Other:\n        return Other(self.v)\n",
    );
    assert!(
        matches!(
            &error,
            TypeError::TraitMethodMismatch { .. } | TypeError::TraitNotSatisfied { .. }
        ),
        "got {error:?}"
    );
}

#[test]
fn ref_clause_requirement_matches_a_parametric_struct_witness() {
    // A requirement's own origin binder and a parametric struct's witness
    // number it differently; the `ref` contracts (receiver and parameter)
    // compare by the binder's position, so the witness conforms.
    ok_std(
        "trait T:\n    def g[o: Origin](self, ref[o] x: Int) -> Int: ...\n    def h[o: Origin](ref[o] self) -> Int: ...\n\nstruct S[n: Int](T):\n    var x: Int\n    def __init__(out self):\n        self.x = Self.n\n    def g[o: Origin](self, ref[o] x: Int) -> Int:\n        return x\n    def h[o: Origin](ref[o] self) -> Int:\n        return self.x\n",
    );
}

#[test]
fn requirement_ref_clause_reads_its_address_space_binder() {
    // A requirement's `ref[_, a]` clauses, the receiver's among them, lower
    // with the requirement's own `AddressSpace` binder in scope.
    ok_std(
        "trait T:\n    def g[a: AddressSpace](self, ref[_, a] x: Int) -> Int: ...\n    def space[a: AddressSpace](ref[_, a] self) -> Int: ...\n\nstruct S(T):\n    var x: Int\n    def __init__(out self):\n        self.x = 1\n    def g[a: AddressSpace](self, ref[_, a] x: Int) -> Int:\n        return Int(a._value) + x\n    def space[a: AddressSpace](ref[_, a] self) -> Int:\n        return Int(a._value)\n",
    );
}

#[test]
fn conformer_may_return_the_parameterized_associated_application_directly() {
    // A conforming struct spells the application as its own return type
    // (`-> Self.IterType[origin_of(self)]`). With the concrete struct substituted
    // for `Self`, the indexed application resolves through the struct's member
    // (`= Bag`) instead of failing as a dependent index.
    ok(
        "trait HasIter:\n    comptime IterType[mut: Bool, //, origin: Origin[mut=mut]]: AnyType\n    def make(ref self) -> Self.IterType[origin_of(self)]: ...\n\n@fieldwise_init\nstruct Bag(Copyable, Movable):\n    var n: Int\n\n@fieldwise_init\nstruct Holder(HasIter):\n    comptime IterType[mut: Bool, //, origin: Origin[mut=mut]] = Bag\n    var v: Int\n    def make(ref self) -> Self.IterType[origin_of(self)]:\n        return Bag(self.v)\n",
    );
}

#[test]
fn conformer_return_application_resolves_to_the_concrete_member() {
    // `Self.IterType[origin_of(self)]` resolves to the struct's member `Bag`, so a
    // body returning a different type is a return mismatch — proving the
    // application resolved concretely rather than staying an unconstrained index.
    let error = err(
        "trait HasIter:\n    comptime IterType[mut: Bool, //, origin: Origin[mut=mut]]: AnyType\n    def make(ref self) -> Self.IterType[origin_of(self)]: ...\n\n@fieldwise_init\nstruct Bag(Copyable, Movable):\n    var n: Int\n\n@fieldwise_init\nstruct Other(Copyable, Movable):\n    var n: Int\n\n@fieldwise_init\nstruct Holder(HasIter):\n    comptime IterType[mut: Bool, //, origin: Origin[mut=mut]] = Bag\n    var v: Int\n    def make(ref self) -> Self.IterType[origin_of(self)]:\n        return Other(self.v)\n",
    );
    assert!(
        matches!(&error, TypeError::TypeMismatch { .. }),
        "got {error:?}"
    );
}

#[test]
fn bound_projection_answers_its_declared_bound_methods() {
    // `items.__iter__()` under `C: Iterable` is `C.IteratorType[origin_of(items)]`,
    // whose declared `Iterator` bound answers `__next__` and, through the nested
    // projection, `Element` (upstream's own `iter()` signature).
    ok_std(
        "def first[C: Iterable](ref items: C) raises StopIteration -> C.IteratorType[origin_of(items)].Element:\n    var it = items.__iter__()\n    return it.__next__()\n",
    );
}

#[test]
fn free_call_associated_result_binds_the_argument_origin() {
    // As the pin: `iter(xs)`'s `IterableType.IteratorType[origin_of(iterable)]`
    // binds `origin_of(xs)` at the call, so it is
    // `List[Int].IteratorType[origin_of(xs)]` and not another place's.
    ok_std(
        "def main():\n    var xs: List[Int] = [1, 2]\n    var it: List[Int].IteratorType[origin_of(xs)] = iter(xs)\n    _ = it^\n",
    );
    let error = err_std(
        "def main():\n    var xs: List[Int] = [1, 2]\n    var ys: List[Int] = [3]\n    var it: List[Int].IteratorType[origin_of(ys)] = iter(xs)\n    _ = it^\n",
    );
    assert!(
        error.to_string().contains("cannot implicitly convert"),
        "got {error:?}"
    );
}

#[test]
fn associated_result_over_a_read_parameter_field_binds_the_place() {
    // As the pin: a read parameter's field is an `Origin[mut=False]` value
    // already, so `w.items.__iter__()` binds it as itself, not as its
    // `ImmOrigin` cast, and returns as the annotation's application.
    ok_std(
        "@fieldwise_init\nstruct Wrap[C: Iterable & Copyable & Deinitable](Copyable):\n    var items: Self.C\n\ndef inner[C: Iterable & Copyable & Deinitable](w: Wrap[C]) -> C.IteratorType[origin_of(w.items)]:\n    return w.items.__iter__()\n",
    );
    let error = err_std(
        "@fieldwise_init\nstruct Wrap[C: Iterable & Copyable & Deinitable](Copyable):\n    var items: Self.C\n\ndef inner[C: Iterable & Copyable & Deinitable](w: Wrap[C], v: Wrap[C]) -> C.IteratorType[origin_of(v.items)]:\n    return w.items.__iter__()\n",
    );
    assert!(
        error.to_string().contains("cannot implicitly convert"),
        "got {error:?}"
    );
}

#[test]
fn a_concrete_associated_result_over_a_parameter_origin_is_rejected() {
    // The member resolves at the declaration, before a call could bind the
    // origin, so the checker names the generic spelling that runs.
    let error = err_std(
        "def f(ref xs: List[Int]) -> List[Int].IteratorType[origin_of(xs)]:\n    return xs.__iter__()\n",
    );
    assert!(
        matches!(&error, TypeError::Unsupported(message) if message.contains("concrete base's associated member")),
        "got {error:?}"
    );
}

#[test]
fn bound_projection_origin_converts_to_no_binder() {
    // As the pin: `origin_of(items)` for `ref[o] items` is not `o` inside an
    // associated application, unlike a struct's origin tail.
    let error = err_std(
        "def it_of[o: ImmOrigin, C: Iterable, //](ref[o] items: C) -> C.IteratorType[o]:\n    return items.__iter__()\n",
    );
    assert!(
        matches!(&error, TypeError::TypeMismatch { found, .. } if found.contains("origin_of(")),
        "got {error:?}"
    );
}

#[test]
fn parameterized_associated_application_rejects_a_wrong_explicit_arity() {
    // The application supplies the explicit (post-`//`) arguments; one origin
    // argument under-applies a two-explicit-parameter member.
    let error = err(
        "trait HasIter:\n    comptime IterType[a_mut: Bool, b_mut: Bool, //, a: Origin[mut=a_mut], b: Origin[mut=b_mut]]: AnyType\n    def make(ref self) -> Self.IterType[origin_of(self)]: ...\n",
    );
    assert!(
        matches!(&error, TypeError::WrongTypeArgCount { .. }),
        "got {error:?}"
    );
}

#[test]
fn abstract_member_application_rejects_an_uninferred_infer_only_parameter() {
    // An application carries the member's whole list; an infer-only
    // parameter no origin argument governs has nothing to infer from
    // through an abstract base.
    let error = err(
        "trait HasM:\n    comptime M[K: AnyType, //, U: AnyType]: AnyType\n\ndef f[T: HasM](x: T.M[Int]):\n    pass\n",
    );
    assert!(
        matches!(&error, TypeError::Unsupported(message)
            if message.contains("the infer-only parameter 'K' of 'M'")
                && message.contains("spell the base as a concrete struct")),
        "got {error:?}"
    );
}

#[test]
fn parameterized_member_must_satisfy_its_declared_bound() {
    // Conformance instantiates the definition's template with placeholder
    // explicit arguments and enforces the requirement's bound; a member that
    // resolves to a non-conforming type is rejected, not waved through on
    // arity alone.
    let error = err(
        "trait NextLike:\n    def step(self) -> Int: ...\n\n@fieldwise_init\nstruct Bag(Copyable, Movable):\n    var n: Int\n\ntrait HasIter:\n    comptime IterType[mut: Bool, //, origin: Origin[mut=mut]]: NextLike\n    def make(ref self) -> Self.IterType[origin_of(self)]: ...\n\n@fieldwise_init\nstruct Holder(HasIter):\n    comptime IterType[mut: Bool, //, origin: Origin[mut=mut]] = Bag\n    var v: Int\n    def make(ref self) -> Bag:\n        return Bag(self.v)\n",
    );
    assert!(
        matches!(&error, TypeError::TraitComptimeMemberMismatch { .. }),
        "got {error:?}"
    );
}

#[test]
fn parameterized_member_satisfying_its_bound_conforms() {
    ok(
        "trait NextLike:\n    def step(self) -> Int: ...\n\n@fieldwise_init\nstruct Stepper(Copyable, Movable, NextLike):\n    var n: Int\n    def step(self) -> Int:\n        return self.n\n\ntrait HasIter:\n    comptime IterType[mut: Bool, //, origin: Origin[mut=mut]]: NextLike\n    def make(ref self) -> Self.IterType[origin_of(self)]: ...\n\n@fieldwise_init\nstruct Holder(HasIter):\n    comptime IterType[mut: Bool, //, origin: Origin[mut=mut]] = Stepper\n    var v: Int\n    def make(ref self) -> Self.IterType[origin_of(self)]:\n        return Stepper(self.v)\n",
    );
}

#[test]
fn conditional_conformance_discharges_a_parameterized_member_bound() {
    // The member's `IteratorContract` bound on `Cursor[Self.T]` holds only
    // where `conforms_to(T, Copyable)`; the struct's conformance condition is
    // the assumption that discharges it — the shape the origin-parameterized
    // collection iterators use.
    ok(
        "trait IteratorContract:\n    comptime Element: Movable\n    def next(self) -> Self.Element: ...\n\ntrait IterableContract:\n    comptime Element: Movable\n    comptime IterType[mut: Bool, //, origin: Origin[mut=mut]]: IteratorContract\n    def make(ref self) -> Self.IterType[origin_of(self)]: ...\n\n@fieldwise_init\nstruct Cursor[T: Movable & Deinitable](IteratorContract where conforms_to(T, Copyable)):\n    comptime Element = Self.T\n    var value: Self.T\n    def next(self) -> Self.T where conforms_to(Self.T, Copyable):\n        return self.value.copy()\n\n@fieldwise_init\nstruct Container[T: Movable & Deinitable](IterableContract where conforms_to(T, Copyable)):\n    comptime Element = Self.T\n    comptime IterType[mut: Bool, //, origin: Origin[mut=mut]] = Cursor[Self.T]\n    var value: Self.T\n    def make(ref self) -> Self.IterType[origin_of(self)] where conforms_to(Self.T, Copyable):\n        return Cursor[Self.T](self.value.copy())\n",
    );
}

#[test]
fn owned_iterable_conformance_binds_iterator_owned_type() {
    // The owned protocol's associated iterator is the monomorphic
    // `IteratorOwnedType` (current Mojo's owned-iterator member), consumed by an
    // ownership-taking `__iter__(var self)`.
    ok(
        "trait Iterator:\n    comptime Element: Movable\n    def __next__(mut self) -> Self.Element: ...\n\ntrait IterableOwned:\n    comptime Element: Movable\n    comptime IteratorOwnedType: Iterator\n    def __iter__(var self) -> Self.IteratorOwnedType: ...\n\n@fieldwise_init\nstruct Drain[T: Movable & Deinitable](Iterator):\n    comptime Element = Self.T\n    var value: Self.T\n    def __next__(mut self) -> Self.T:\n        return self.value^\n\n@fieldwise_init\nstruct Bucket[T: Movable & Deinitable](IterableOwned):\n    comptime Element = Self.T\n    comptime IteratorOwnedType = Drain[Self.T]\n    var value: Self.T\n    def __iter__(var self) -> Drain[Self.T]:\n        return Drain[Self.T](self.value^)\n",
    );
}

#[test]
fn owned_iterable_rejects_the_legacy_owned_iter_member_name() {
    // The owned protocol's iterator member is now `IteratorOwnedType`. A
    // conformer that keeps the pre-migration `OwnedIter` name cannot name its own
    // `Self.IteratorOwnedType`, the exact contract `IterableOwned.__iter__`
    // requires — the same failure the bundled `List` would hit if the trait and
    // its conformance drifted apart.
    let error = err(
        "trait Iterator:\n    comptime Element: Movable\n    def __next__(mut self) -> Self.Element: ...\n\ntrait IterableOwned:\n    comptime Element: Movable\n    comptime IteratorOwnedType: Iterator\n    def __iter__(var self) -> Self.IteratorOwnedType: ...\n\n@fieldwise_init\nstruct IntDrain(Iterator):\n    comptime Element = Int\n    var value: Int\n    def __next__(mut self) -> Int:\n        return self.value\n\n@fieldwise_init\nstruct IntBucket(IterableOwned):\n    comptime Element = Int\n    comptime OwnedIter = IntDrain\n    var value: Int\n    def __iter__(var self) -> Self.IteratorOwnedType:\n        return IntDrain(self.value)\n",
    );
    assert!(
        matches!(&error, TypeError::NoSuchAssociatedType { .. }),
        "got {error:?}"
    );
}

#[test]
fn variadic_struct_tuple_field_needs_a_destructible_pack() {
    // A `struct S[*Ts]` template is checked once, with its pack symbolic. A
    // `Tuple` field over the pack is `Deinitable` only when the pack's bound
    // proves it, as the pin requires.
    ok_std(
        "struct Pair[*Ts: Copyable & Deinitable](Copyable, Movable):\n    var storage: Tuple[*Self.Ts]\n\ndef main():\n    pass\n",
    );
    assert!(matches!(
        err_std("struct Pair[*Ts: Copyable](Copyable, Movable):\n    var storage: Tuple[*Self.Ts]\n\ndef main():\n    pass\n"),
        TypeError::FieldNotDeinitable { field, ty } if field == "storage" && ty == "Tuple[*Ts]"
    ));
}

#[test]
fn storage_annotations_require_bound_origin_slots() {
    // A struct field naming an origin-slotted generic bare is not concrete;
    // a local annotation omitting the origin slot fails to infer it. Both
    // mirror the pinned upstream's rejections.
    let holder = "@fieldwise_init\nstruct Holder[m: Bool, //, o: Origin[mut=m]]:\n    var value: Pointer[List[Int], o]\n\n";
    let bare_field = format!(
        "{holder}@fieldwise_init\nstruct Wrap:\n    var inner: Holder\n\ndef main():\n    pass\n"
    );
    assert!(matches!(err(&bare_field), TypeError::NotConcrete(shown) if shown == "Holder[_]"));

    // A bare generic on an UNINITIALIZED local has nothing to infer from and
    // is not concrete; with an initializer the whole parameter list may infer
    // (the pinned upstream accepts `var v: StringSlice = ...` the same way).
    let uninitialized_local = format!(
        "{holder}def main():\n    var data: List[Int] = [7]\n    ref r = data\n    var v: Holder\n    v = Holder(Pointer(to=r))\n    print(v.value[][0])\n"
    );
    assert!(
        matches!(err(&uninitialized_local), TypeError::NotConcrete(shown) if shown == "Holder[_]"),
        "{:?}",
        err(&uninitialized_local)
    );

    let initialized_bare = format!(
        "{holder}def main():\n    var data: List[Int] = [7]\n    ref r = data\n    var v: Holder = Holder(Pointer(to=r))\n    print(v.value[][0])\n"
    );
    assert!(check_with_std(&initialized_bare).is_ok());

    // The inference positions stay lenient: a constructor expression with a
    // value argument, and a bare origin-slotted generic function parameter.
    let ctor = format!(
        "{holder}def main():\n    var data: List[Int] = [7]\n    ref r = data\n    var v = Holder(Pointer(to=r))\n    print(v.value[][0])\n"
    );
    assert!(check_with_std(&ctor).is_ok());

    let bare_param = format!(
        "{holder}def read(h: Holder) -> Int:\n    return h.value[][0]\n\ndef main():\n    var data: List[Int] = [7]\n    ref r = data\n    print(read(Holder(Pointer(to=r))))\n"
    );
    assert!(check_with_std(&bare_param).is_ok());
}

#[test]
fn an_origin_mismatch_names_a_closure_argument_by_its_closure_trait() {
    // Upstream: `cannot implicitly convert 'P[def(x: Int) -> Int,
    // origin_of(a)]' value to 'P[def(x: Int) -> Int, origin_of(b)]'`.
    let error = err(
        "@fieldwise_init\nstruct P[F: Movable & Deinitable, o: Origin[mut=True]](Movable):\n    var f: Self.F\n    var p: Pointer[Int, Self.o]\n\ndef main():\n    var n = 3\n    var a = 1\n    var b = 2\n    def add(x: Int) {imm n} -> Int:\n        return x + n\n    var p = P(add, Pointer(to=a))\n    var q = P(add, Pointer(to=b))\n    q = p^\n",
    );
    assert!(
        matches!(&error, TypeError::OriginIdentityMismatch { found, expected }
            if found == "P[def(x: Int) -> Int, origin_of(a)]"
                && expected == "P[def(x: Int) -> Int, origin_of(b)]"),
        "got {error:?}"
    );
}

#[test]
fn an_origin_mismatch_names_the_parameters_of_two_origins() {
    // Upstream's diagnostic names both: it lacks evidence for `identical(a,
    // origin_of(b))`.
    let error = err(
        "def hold[a: Origin[mut=True], b: Origin[mut=True]](p: Pointer[Int, a], q: Pointer[Int, b]) -> Pointer[Int, a]:\n    return q\n\ndef main():\n    pass\n",
    );
    let shown = error.to_string();
    assert!(
        shown.contains("Pointer[Int, a]") && shown.contains("Pointer[Int, b]"),
        "got {shown}"
    );
}

#[test]
fn struct_origin_arguments_are_part_of_checked_identity() {
    // A view local bound over one origin cannot be rebound to a view over
    // another (upstream: `cannot implicitly convert 'P[origin_of(ys)]' value
    // to 'P[origin_of(xs)]'`), whether the local is inferred or annotated bare,
    // and a call result carries the origin its contract binds at the call.
    let view = "@fieldwise_init\nstruct P[m: Bool, //, o: Origin[mut=m]]:\n    var src: Pointer[List[Int], Self.o]\n\n";
    for local in ["var p = P(Pointer(to=xs))", "var p: P = P(Pointer(to=xs))"] {
        let error = err(&format!(
            "{view}def main():\n    var xs = List[Int]()\n    var ys = List[Int]()\n    {local}\n    p = P(Pointer(to=ys))\n"
        ));
        assert!(
            matches!(&error, TypeError::OriginIdentityMismatch { found, expected }
                if found == "P[origin_of(ys)]" && expected == "P[origin_of(xs)]"),
            "got {error:?}"
        );
    }
    let same = format!(
        "{view}def main():\n    var xs = List[Int]()\n    var p = P(Pointer(to=xs))\n    p = P(Pointer(to=xs))\n"
    );
    ok(&same);
    let call_result = format!(
        "{view}struct Box:\n    var items: List[Int]\n\n    def __init__(out self):\n        self.items = List[Int]()\n\n    def view(ref self) -> P[origin_of(self.items)]:\n        return P(Pointer(to=self.items))\n\ndef main():\n    var b = Box()\n    var c = Box()\n    var v = b.view()\n    v = c.view()\n"
    );
    assert!(
        matches!(err(&call_result), TypeError::OriginIdentityMismatch { found, expected }
            if found == "P[origin_of(c.items)]" && expected == "P[origin_of(b.items)]"),
        "got {:?}",
        err(&call_result)
    );
}

#[test]
fn struct_binder_origin_is_rigid_inside_its_methods() {
    // A field typed `RefBox[Self.origin]` takes no box over another origin;
    // the struct's own binder spells by name, as upstream prints it.
    let src = "@fieldwise_init\nstruct RefBox[origin: Origin[mut=True]]:\n    var value: Pointer[List[Int], Self.origin]\n\n@fieldwise_init\nstruct Carrier[origin: Origin[mut=True]]:\n    var slot: RefBox[Self.origin]\n\n    def restash(mut self, mut other: List[Int]):\n        self.slot = RefBox(Pointer(to=other))\n\ndef main():\n    pass\n";
    assert!(
        matches!(err(src), TypeError::OriginIdentityMismatch { found, expected }
            if found == "RefBox[origin_of(other)]" && expected == "RefBox[origin]"),
        "got {:?}",
        err(src)
    );
}

#[test]
fn nested_origin_slotted_type_argument_must_bind_its_slot() {
    // Only the outermost application of a parameter or initialized-local
    // annotation infers an omitted origin slot; `List[Holder]` and
    // `List[Holder[_]]` are not concrete anywhere, as at the pin.
    let holder = "@fieldwise_init\nstruct Holder[m: Bool, //, o: Origin[mut=m]]:\n    var value: Pointer[List[Int], Self.o]\n\n";
    for spelling in ["List[Holder]", "List[Holder[_]]"] {
        let error = err(&format!(
            "{holder}def stash(mut sink: {spelling}):\n    pass\n\ndef main():\n    pass\n"
        ));
        assert!(
            matches!(&error, TypeError::NotConcrete(shown) if shown == "Holder[_]"),
            "{spelling}: got {error:?}"
        );
    }
    ok(&format!(
        "{holder}def main():\n    var xs = List[Int]()\n    var sink = List[Holder[origin_of(xs)]]()\n    sink.append(Holder(Pointer(to=xs)))\n    print(len(sink))\n"
    ));
}

#[test]
fn argument_exclusivity_judges_carried_origins() {
    // Two parameters naming one origin binder, a `mut` place against a
    // carried origin, and a `mut self` whose binder is bound to the same
    // storage all reject with upstream's text; a generic `T` names no origin.
    let boxed = "@fieldwise_init\nstruct RefBox[origin: Origin[mut=True]]:\n    var value: Pointer[List[Int], Self.origin]\n\n";
    let stash = format!(
        "{boxed}def stash[o: Origin[mut=True]](mut sink: List[RefBox[o]], var box: RefBox[o]):\n    sink.append(box^)\n\ndef main():\n    var local = List[Int]()\n    ref view = local\n    var sink = List[RefBox[origin_of(view)]]()\n    stash(sink, RefBox(Pointer(to=view)))\n"
    );
    assert!(
        matches!(err(&stash), TypeError::AliasingArguments { first, first_mutable: true, second, second_mutable: true, callee, .. }
            if first == "sink" && second == "box" && callee == "stash"),
        "got {:?}",
        err(&stash)
    );
    let own_place = format!(
        "{boxed}def f[o: Origin[mut=True]](mut xs: List[Int], b: RefBox[o]):\n    xs.append(b.value[][0])\n\ndef main():\n    var xs = List[Int]()\n    f(xs, RefBox(Pointer(to=xs)))\n"
    );
    assert!(
        matches!(err(&own_place), TypeError::AliasingArguments { first, first_mutable: true, second, .. }
            if first == "xs" && second == "b"),
        "got {:?}",
        err(&own_place)
    );
    let receiver = format!(
        "{boxed}@fieldwise_init\nstruct Stasher[o: Origin[mut=True]]:\n    var count: Int\n\n    def stash(mut self, mut sink: List[RefBox[Self.o]], var box: RefBox[Self.o]):\n        sink.append(box^)\n\ndef main():\n    var local = List[Int]()\n    ref view = local\n    var s = Stasher[origin_of(view)](0)\n    var sink = List[RefBox[origin_of(view)]]()\n    s.stash(sink, RefBox(Pointer(to=view)))\n"
    );
    assert!(
        matches!(err(&receiver), TypeError::AliasingArguments { first, first_mutable: true, second, .. }
            if first == "self" && second == "sink"),
        "got {:?}",
        err(&receiver)
    );
    ok(&format!(
        "{boxed}def main():\n    var local = List[Int]()\n    ref view = local\n    var sink = List[RefBox[origin_of(view)]]()\n    sink.append(RefBox(Pointer(to=view)))\n    print(len(sink))\n"
    ));
}

#[test]
fn ref_binding_argument_is_judged_as_the_place_it_borrows() {
    // Each call reaches one place twice through a `ref` binding, and rejects
    // in the pin's words, naming the pair in argument order.
    let prelude = "@fieldwise_init\nstruct P(Movable):\n    var a: Int\n    var s: String\n\n    def m(mut self, mut x: Int):\n        x += 1\n\n    def eat(var self, b: String):\n        print(b)\n\ndef add(mut a: Int, mut b: Int):\n    a += b\n\ndef put(mut a: String, b: String):\n    a = b.copy()\n\ndef keep(var a: String, b: String):\n    print(a, b)\n\ndef main():\n    var x = 1\n    var y = 2\n    var s = String(\"s\")\n    var xs: List[String] = [\"a\", \"b\"]\n    var p = P(1, \"s\")\n";
    for (body, first, first_mutable, second, second_mutable) in [
        ("ref r = x\n    add(r, x)", "a", true, "b", true),
        (
            "ref r = x\n    ref q = r\n    add(r, q)",
            "a",
            true,
            "b",
            true,
        ),
        ("ref r = x\n    add(b=x, a=r)", "a", true, "b", true),
        ("ref r = s\n    put(r, s)", "a", true, "b", false),
        ("ref r = s\n    put(s, r)", "a", true, "b", false),
        ("ref r = s\n    keep(s^, r)", "a", true, "b", false),
        ("ref r = p\n    add(r.a, p.a)", "a", true, "b", true),
        ("ref r = p\n    p.m(r.a)", "self", true, "x", true),
        ("ref r = p\n    r.m(p.a)", "self", true, "x", true),
        ("p^.eat(p.s)", "self", true, "b", false),
        (
            "ref r = x if y > 1 else y\n    add(r, y)",
            "a",
            true,
            "b",
            true,
        ),
        (
            "ref r = xs[0]\n    xs[1] += r",
            "self",
            true,
            "other",
            false,
        ),
        (
            "for ref e in xs:\n        put(e, xs[0])",
            "a",
            true,
            "b",
            false,
        ),
    ] {
        let error = err_std(&format!("{prelude}    {body}\n"));
        assert!(
            matches!(&error, TypeError::AliasingArguments { first: left, first_mutable: left_mutable, second: right, second_mutable: right_mutable, .. }
                if left == first && *left_mutable == first_mutable && right == second && *right_mutable == second_mutable),
            "{body}: got {error:?}"
        );
    }
}

#[test]
fn read_receiver_aliasing_mut_argument_is_rejected() {
    // A receiver read beside a `mut` argument reaching its storage (a field,
    // a list element, or through a `ref` binding of the receiver) rejects in
    // the pin's words, naming the read `self` first; a trivially copied
    // receiver and a receiver over other storage do not.
    let shelf = "struct Shelf:\n    var xs: List[Int]\n    var n: Int\n\n    def __init__(out self):\n        self.xs = List[Int]()\n        self.xs.append(1)\n        self.n = 0\n\n    def bump(self, mut hits: Int):\n        hits += 1\n\n";
    for call in [
        "s.bump(s.n)",
        "s.bump(s.xs[0])",
        "ref r = s\n    r.bump(s.n)",
    ] {
        let src = format!("{shelf}def main():\n    var s = Shelf()\n    {call}\n");
        let error = err_std(&src);
        assert!(
            matches!(&error, TypeError::AliasingArguments { first, first_mutable: false, second, second_mutable: true, callee, .. }
                if first == "self" && second == "hits" && callee == "bump"),
            "{call}: got {error:?}"
        );
        assert_eq!(
            error.to_string(),
            "aliasing values passed immutably to 'self' argument and passed mutably to 'hits' argument in 'bump' call"
        );
    }
    ok_std(&format!(
        "{shelf}def main():\n    var s = Shelf()\n    var t = Shelf()\n    s.bump(t.n)\n"
    ));
    // An operator's receiver is judged the same way, naming its dunder.
    let operator = "@fieldwise_init\nstruct C(Copyable):\n    var v: List[Int]\n\n    def __lt__(self, mut o: Self) -> Bool:\n        return True\n\ndef main():\n    var c = C(List[Int]())\n    print(c < c)\n";
    assert!(
        matches!(err_std(operator), TypeError::AliasingArguments { first, second, callee, .. }
            if first == "self" && second == "o" && callee == "__lt__"),
        "got {:?}",
        err_std(operator)
    );
    ok_std(
        "@fieldwise_init\nstruct P(TrivialRegisterPassable):\n    var v: Int\n\n    def bump(self, mut hits: Int):\n        hits += 1\n\ndef main():\n    var p = P(1)\n    p.bump(p.v)\n",
    );
}

#[test]
fn builtin_origin_values_bind_struct_origin_slots() {
    // The untracked/unsafe-any builtins fill a struct's explicit origin slot
    // in either permission, and an unresolvable origin-shaped argument reports
    // the origin diagnostic rather than an arity count against the erased
    // binder.
    ok_std(
        "@fieldwise_init\nstruct Holder[o: Origin]:\n    var p: Pointer[Int, Self.o]\n\ndef f(h: Holder[MutUntrackedOrigin]) -> Int:\n    return h.p[0]\n\ndef g(h: Holder[ImmUnsafeAnyOrigin]) -> Int:\n    return h.p[0]\n\ndef main():\n    pass\n",
    );
    let src = "@fieldwise_init\nstruct Holder[o: Origin]:\n    var p: Pointer[Int, Self.o]\n\ndef f(h: Holder[Bogus]) -> Int:\n    return 1\n\ndef main():\n    pass\n";
    assert!(
        matches!(err_std(src), TypeError::TypeMismatch { context, .. } if context == "explicit origin argument"),
        "{:?}",
        err_std(src)
    );
}

#[test]
fn origin_conversion_reads_through_any_origin_callee() {
    // A user alias of `Origin[mut=False]` and the bare `Origin` convert an
    // origin through the declared initializer, as `ImmOrigin` does.
    ok_std(
        "struct S[o: Origin]:\n    def __init__(out self):\n        pass\n\ncomptime MyImm = Origin[mut=False]\n\ndef f[o: MutOrigin](ref[o] x: Int):\n    var a: S[MyImm(o)] = S[ImmOrigin(o)]()\n    var b: S[Origin(o)] = S[ImmOrigin(o)]()\n",
    );
}

#[test]
fn origin_cast_from_is_rejected() {
    // `Origin` declares no `cast_from`, so the removed spelling names no
    // origin, as the pin's "'ImmOrigin' value has no attribute 'cast_from'".
    let src = "struct Cell[m: Bool, //, o: Origin[mut=m]]:\n    var p: Pointer[Int, Self.o]\n    def __init__(out self, ref [Self.o] x: Int):\n        self.p = Pointer(to=x)\n    def first(self) -> ref[Origin[mut=False].cast_from[Self.o]] Int:\n        return self.p[]\n\ndef main():\n    var x = 4\n    var c = Cell(x)\n    print(c.first())\n";
    let TypeError::Unsupported(message) = err(src) else {
        panic!("expected the cast to name no origin");
    };
    assert!(
        message.contains("origin clauses must name origins or parameter places"),
        "{message}"
    );
}

#[test]
fn result_names_origin_of_non_register_passable_generic_struct() {
    // A generic struct that never declares `RegisterPassable` has memory
    // whatever its arguments, so a result may name the origin of a
    // non-`ref` parameter or receiver of it, or of a field path under one.
    ok_std(
        "@fieldwise_init\nstruct W[T: Copyable & Deinitable](Copyable, Deinitable):\n    var t: Self.T\n\n    def get(self) -> ref[origin_of(self.t)] Self.T:\n        return self.t\n\ndef whole[T: Copyable & Deinitable](mut w: W[T]) -> ref[origin_of(w)] W[T]:\n    return w\n\ndef field[T: Copyable & Deinitable](w: W[T]) -> ref[origin_of(w.t)] T:\n    return w.t\n\ndef main():\n    var w = W(1)\n    print(whole(w).t, w.get())\n",
    );
    let TypeError::ReturnedOriginRegisterPassable { place, ty: None } = err_std(
        "def keep[T: Copyable](mut items: Optional[T]) -> ref[origin_of(items)] Optional[T]:\n    return items\n",
    ) else {
        panic!("expected a possibly register-passable result origin");
    };
    assert_eq!(place, "items");
}

#[test]
fn rejects_bare_move_initializer_parameter() {
    let TypeError::Unsupported(message) = err(
        "struct Buf:\n    var n: Int\n    def __init__(out self, n: Int):\n        self.n = n\n    def __init__(out self, *, move: Self):\n        self.n = move.n\n",
    ) else {
        panic!("expected an unsupported-feature error");
    };
    assert!(
        message.contains("deinit move"),
        "unexpected diagnostic: {message}"
    );
}

#[test]
fn rejects_a_capturing_closure_bound_to_an_unqualified_def_parameter() {
    // The closure's storage does not convert to a run-time `def(...)`
    // value, as the pin's "cannot be converted" verdict.
    let error = err_std(
        "def apply_twice(callback: def(Int) -> None):\n    pass\n\ndef total() -> Int:\n    var sum: Int = 0\n    def add(value: Int) {mut sum}:\n        sum += value\n    apply_twice(add)\n    return sum\n",
    );
    assert!(
        matches!(&error, TypeError::TypeMismatch { context, .. }
            if context == "argument 'callback' to 'apply_twice'"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn callable_conformance_requires_a_read_receiver() {
    for receiver in ["mut self", "ref self", "var self"] {
        let src = format!(
            "@fieldwise_init\nstruct Counter(def(Int) -> Int):\n    var total: Int\n    def __call__({receiver}, amount: Int) -> Int:\n        return self.total + amount\n"
        );
        let error = err_std(&src);
        assert!(
            matches!(&error, TypeError::TraitMethodMismatch { method, .. } if method == "__call__"),
            "{receiver}: unexpected error: {error:?}"
        );
    }
    // Without a `def(...)` conformance, a `mut self` `__call__` is a method
    // the struct's value calls directly.
    ok_std(
        "@fieldwise_init\nstruct Counter:\n    var total: Int\n    def __call__(mut self, amount: Int) -> Int:\n        self.total += amount\n        return self.total\n\ndef main():\n    var c = Counter(10)\n    print(c(5), c(2))\n",
    );
}

#[test]
fn movable_where_false_gates_transfers_but_not_deinit_consumption() {
    let pinned = "struct Pinned(Movable where False):\n    var id: Int\n    def __init__(out self, id: Int):\n        self.id = id\n";

    // Rebinding and returning transfers reject.
    for tail in [
        "def main():\n    var p = Pinned(1)\n    var q = p^\n",
        "def make() -> Pinned:\n    var p = Pinned(1)\n    return p^\n",
    ] {
        let source = format!("{pinned}\n{tail}");
        assert!(
            matches!(
                err(&source),
                TypeError::TraitNotSatisfied { trait_name, .. } if trait_name == "Movable"
            ),
            "expected a Movable rejection for: {tail}"
        );
    }

    // A transfer into a `var` argument is forwarded in place, as the pin
    // passes an owned argument by address: no move, so no `Movable`.
    ok(&format!(
        "{pinned}\ndef take(var value: Pinned) -> Int:\n    return value.id\n\ndef main():\n    var p = Pinned(1)\n    print(take(p^))\n"
    ));

    // `deinit self` consumption is not a move: the explicit-destroy pattern
    // stays legal for a non-Movable linear value.
    ok(
        "@explicit_destroy(\"release the handle\")\nstruct Handle(Movable where False, Deinitable where False):\n    var id: Int\n    def __init__(out self, id: Int):\n        self.id = id\n    def release(deinit self):\n        pass\n\ndef main():\n    var h = Handle(7)\n    h^.release()\n",
    );

    // A Copyable value still passes by value without `^`.
    ok(
        "@fieldwise_init\nstruct Note(Copyable, Movable where False):\n    var id: Int\n\ndef read(value: Note) -> Int:\n    return value.id\n\ndef main():\n    var n = Note(2)\n    print(read(n))\n",
    );

    // A satisfied condition keeps the ordinary move path.
    ok(
        "struct Free(Movable where True):\n    var id: Int\n    def __init__(out self, id: Int):\n        self.id = id\n\ndef main():\n    var f = Free(3)\n    var g = f^\n",
    );
}

#[test]
fn trivially_predicates_serve_where_clauses_but_not_bounds() {
    // A where clause selects on triviality through the checked seam.
    let custom = "struct Custom(Copyable):\n    var x: Int\n    def __init__(out self, x: Int):\n        self.x = x\n    def __init__(out self, *, copy: Self):\n        self.x = copy.x\n\n";
    let generic =
        "def bitwise[T: Copyable](value: T) -> Int where IsTriviallyCopyable[T]:\n    return 1\n\n";
    ok(&format!(
        "{generic}def main():\n    var chosen = bitwise(42)\n"
    ));
    assert!(matches!(
        err(&format!(
            "{custom}{generic}def main():\n    var chosen = bitwise(Custom(1))\n"
        )),
        TypeError::BadCall { .. }
    ));

    // The predicate names are not traits: a bound spelling stays rejected.
    assert!(matches!(
        err("def f[T: IsTriviallyMovable](value: T) -> Int:\n    return 1\n"),
        TypeError::UnknownTrait(name) if name == "IsTriviallyMovable"
    ));
}

#[test]
fn trivial_register_passable_bound_serves_trivially_where_clauses() {
    // The predicate's first disjunct — `conforms_to(T, TrivialRegisterPassable)`
    // — proves triviality from the bound alone.
    ok_std(
        "def f[T: TrivialRegisterPassable](value: T) -> Int where IsTriviallyMovable[T]:\n    return 1\n\ndef main():\n    var chosen = f(42)\n",
    );
}

#[test]
fn pre_rename_trivially_spelling_is_not_a_where_proposition() {
    // The old spelling is gone upstream with no deprecated alias; it no longer
    // reads as a predicate anywhere, including where clauses.
    assert!(matches!(
        err("def f[T: Copyable](value: T) -> Int where TriviallyCopyable[T]:\n    return 1\n\ndef main():\n    var chosen = f(42)\n"),
        TypeError::Unsupported(reason) if reason == "unsupported generic where proposition"
    ));
}

#[test]
fn where_clause_messages_are_retained_without_changing_constraint_semantics() {
    ok(
        "def enabled[T: AnyType](value: T) -> Int where (True, \"enabled only\"):\n    return 1\n\ndef main():\n    var result = enabled(42)\n",
    );

    let TypeError::BadCall { reason, .. } = err(
        "def disabled[T: AnyType](value: T) -> Int where (False, \"this overload is disabled\"):\n    return 1\n\ndef main():\n    var result = disabled(42)\n",
    ) else {
        panic!("expected a failed generic-constraint call");
    };
    assert_eq!(reason, "constraint failed: this overload is disabled");

    let TypeError::Unsupported(message) =
        err("def invalid[T: AnyType](value: T) where (True, 7):\n    pass\n")
    else {
        panic!("expected an invalid where-message diagnostic");
    };
    assert!(message.contains("must be a string literal"), "{message}");

    // Method availability compiles through the same retained wrapper
    // instead of treating the tuple as a new proposition; the pin rejects a
    // trait requirement's clause.
    let TypeError::Unsupported(message) = err(
        "trait Selects:\n    def select[T: AnyType](self, value: T) -> Int where (True, \"select is available\"): ...\n",
    ) else {
        panic!("expected a trait-method where rejection");
    };
    assert_eq!(
        message,
        "'where' clauses on trait methods are not supported"
    );
    ok(
        "struct Selector:\n    def select[T: AnyType](self, value: T) -> Int where (True, \"select is available\"):\n        return 1\n",
    );

    // Conditional conformances consume the same tuple shape while deciding
    // lifecycle capabilities; the message never changes the predicate value.
    let TypeError::TraitNotSatisfied { reason, .. } = err(
        "struct Pinned(Movable where (False, \"pinned values cannot move\")):\n    var id: Int\n    def __init__(out self, id: Int):\n        self.id = id\n\ndef main():\n    var value = Pinned(1)\n    var moved = value^\n",
    ) else {
        panic!("expected a failed conditional conformance");
    };
    assert_eq!(reason.as_deref(), Some("pinned values cannot move"));

    let TypeError::Unsupported(message) =
        err("struct Invalid(Movable where (False, 7)):\n    var id: Int\n")
    else {
        panic!("expected invalid conditional-conformance message syntax");
    };
    assert!(message.contains("must be a string literal"), "{message}");
}

#[test]
fn diagnostic_where_clauses_cover_structs_and_comptime_declarations() {
    ok(
        "@fieldwise_init\nstruct Box[n: Int] where (n > 0, \"positive size required\"):\n    var value: Int\n\ndef main():\n    var value = Box[1](1)\n",
    );
    let TypeError::BadCall { reason, .. } = err(
        "struct Box[n: Int] where (n > 0, \"positive size required\"):\n    var value: Int\n\ndef main():\n    var value: Box[0]\n",
    ) else {
        panic!("expected a failed struct constraint");
    };
    assert_eq!(reason, "constraint failed: positive size required");

    ok(
        "struct CopyToken(Copyable, Movable):\n    var value: Int\n\nstruct Factory:\n    comptime Selected[T: AnyType]: AnyType where (conforms_to(T, Copyable), \"Copyable type required\") = T\n\ndef main():\n    var value: Factory.Selected[CopyToken]\n",
    );
    let TypeError::BadCall { reason, .. } = err(
        "struct Token(Movable):\n    var value: Int\n\nstruct Factory:\n    comptime Selected[T: AnyType]: AnyType where (conforms_to(T, Copyable), \"Copyable type required\") = T\n\ndef main():\n    var value: Factory.Selected[Token]\n",
    ) else {
        panic!("expected a failed parameterized associated-member constraint");
    };
    assert_eq!(reason, "constraint failed: Copyable type required");

    // A constrained constant is a generator type: an unread one is never
    // checked, and a read proves its clauses where it instantiates it.
    ok("comptime N: Int where (True, \"N enabled\") = 1\n\ndef main():\n    var x: Int = N\n");
    ok("comptime N: Int where (False, \"N unavailable\") = 1\n");
    let TypeError::GeneratorConversion { found, expected } = err(
        "comptime N: Int where (False, \"N unavailable\") = 1\n\ndef main():\n    var x: Int = N\n",
    ) else {
        panic!("expected a read to reject the unproven constant");
    };
    assert_eq!(
        (found.as_str(), expected.as_str()),
        ("__generator_type Int where False", "Int")
    );

    let TypeError::Unsupported(message) =
        err("trait Invalid:\n    comptime Item: AnyType where (True, 7)\n")
    else {
        panic!("expected invalid trait comptime message syntax");
    };
    assert!(message.contains("must be a string literal"), "{message}");
}

#[test]
fn repeated_where_clauses_keep_independent_messages_across_declaration_families() {
    // Free function: both clauses hold, the call succeeds; the first failing
    // clause reports its own message regardless of position.
    ok(
        "def pick[n: Int]() -> Int where (n > 0, \"positive required\") where (n < 10, \"single digit required\"):\n    return n\n\ndef main():\n    var result = pick[5]()\n",
    );
    let TypeError::BadCall { reason, .. } = err(
        "def pick[n: Int]() -> Int where (n > 0, \"positive required\") where (n < 10, \"single digit required\"):\n    return n\n\ndef main():\n    var result = pick[0]()\n",
    ) else {
        panic!("expected the first clause to reject the call");
    };
    assert_eq!(reason, "constraint failed: positive required");
    let TypeError::BadCall { reason, .. } = err(
        "def pick[n: Int]() -> Int where (n > 0, \"positive required\") where (n < 10, \"single digit required\"):\n    return n\n\ndef main():\n    var result = pick[10]()\n",
    ) else {
        panic!("expected the second clause to reject the call");
    };
    assert_eq!(reason, "constraint failed: single digit required");

    // Struct declarations retain each clause on the declaration parameters.
    ok(
        "@fieldwise_init\nstruct Box[n: Int] where (n > 0, \"positive size\") where (n < 10, \"small size\"):\n    var value: Int\n\ndef main():\n    var value = Box[5](1)\n",
    );
    let TypeError::BadCall { reason, .. } = err(
        "struct Box[n: Int] where (n > 0, \"positive size\") where (n < 10, \"small size\"):\n    var value: Int\n\ndef main():\n    var value: Box[12]\n",
    ) else {
        panic!("expected the second struct clause to reject the application");
    };
    assert_eq!(reason, "constraint failed: small size");

    // Method availability keeps one entry per clause and reports the failing
    // clause's own message.
    let TypeError::BadCall { reason, .. } = err(
        "@fieldwise_init\nstruct Selector:\n    var marker: Int\n    def select[T: AnyType](self, value: T) -> Int where (True, \"enabled\") where (False, \"selection disabled\"):\n        return 1\n\ndef main():\n    var selector = Selector(0)\n    print(selector.select(42))\n",
    ) else {
        panic!("expected the second method clause to reject the call");
    };
    assert_eq!(reason, "constraint failed: selection disabled");

    // A read of a non-generic constant proves every clause.
    ok(
        "comptime N: Int where (True, \"m1\") where (True, \"m2\") = 1\n\ndef main():\n    var x: Int = N\n",
    );
    let TypeError::GeneratorConversion { found, .. } = err(
        "comptime N: Int where (True, \"m1\") where (False, \"m2\") = 1\n\ndef main():\n    var x: Int = N\n",
    ) else {
        panic!("expected the second comptime clause to reject the read");
    };
    assert_eq!(found, "__generator_type Int where False");

    // Parameterized associated members carry the full clause list to each
    // projection.
    let TypeError::BadCall { reason, .. } = err(
        "struct Token(Movable):\n    var value: Int\n\nstruct Factory:\n    comptime Selected[T: AnyType]: AnyType where (True, \"m1\") where (conforms_to(T, Copyable), \"Copyable type required\") = T\n\ndef main():\n    var value: Factory.Selected[Token]\n",
    ) else {
        panic!("expected the second associated-member clause to reject the projection");
    };
    assert_eq!(reason, "constraint failed: Copyable type required");

    // A trait requirement declares no clause, repeated or not, as the pin
    // rejects it.
    assert!(matches!(
        err(
            "trait Selects:\n    def select[T: AnyType](self, value: T) -> Int where (True, \"m1\") where (True, \"m2\"): ...\n",
        ),
        TypeError::Unsupported(message) if message == "'where' clauses on trait methods are not supported"
    ));
}

#[test]
fn method_where_message_surfaces_when_availability_filters_the_candidate() {
    let TypeError::BadCall { reason, .. } = err(
        "@fieldwise_init\nstruct Selector:\n    var marker: Int\n    def select[T: AnyType](self, value: T) -> Int where (False, \"selection disabled\"):\n        return 1\n\ndef main():\n    var selector = Selector(0)\n    print(selector.select(42))\n",
    ) else {
        panic!("expected method availability to reject the call");
    };
    assert_eq!(reason, "constraint failed: selection disabled");
}

#[test]
fn overloaded_function_where_message_surfaces_only_for_one_compatible_candidate() {
    let TypeError::BadCall { reason, .. } = err(
        "def select[T: AnyType](value: T) -> Int where (False, \"generic selection disabled\"):\n    return 1\n\ndef select(value: Int, extra: Int) -> Int:\n    return 2\n\ndef main():\n    var result = select(42)\n",
    ) else {
        panic!("expected overload availability to reject the call");
    };
    assert_eq!(reason, "constraint failed: generic selection disabled");

    ok(
        "def select[T: AnyType](value: T) -> Int where (False, \"generic selection disabled\"):\n    return 1\n\ndef select(value: Int) -> Int:\n    return 2\n\ndef main():\n    var result = select(42)\n",
    );

    let TypeError::BadCall { reason, .. } = err(
        "def select[T: AnyType](value: T) -> Int where (False, \"generic selection disabled\"):\n    return 1\n\ndef select[U: AnyType](value: U, extra: Int = 0) -> Int where (False, \"fallback selection disabled\"):\n    return 2\n\ndef main():\n    var result = select(42)\n",
    ) else {
        panic!("expected both overload availability clauses to reject the call");
    };
    assert_eq!(reason, "no overload matches the supplied arguments");
}

#[test]
fn a_selected_method_overload_reports_its_own_failed_copy() {
    let declared = "struct Box(Copyable):\n    var x: Int\n\n    def __init__(out self, x: Int):\n        self.x = x\n\nstruct M(Copyable):\n    def __init__(out self):\n        pass\n\n    def f(self, var a: List[Box]) -> Int:\n        return 1\n\n    def f[T: AnyType](self, a: T, *rest: Int) -> Int:\n        return 2\n\n    def g(self, var **kw: Box) -> Int:\n        return 1\n\ndef main():\n    var m = M()\n    var b = Box(3)\n";
    for (call, context) in [
        ("m.f([b])", "argument 1 to 'List'"),
        ("m.g(a=b)", "keyword 'a' collected by method 'g'"),
    ] {
        let error = err_std(&format!("{declared}    print({call})\n")).to_string();
        assert!(
            error.contains("cannot be implicitly copied") && error.contains(context),
            "{call}: {error}"
        );
    }
}

#[test]
fn generic_comptime_aliases_expand_in_type_positions() {
    // Direct expansion, alias-of-alias, alias as a generic argument, and a
    // value-parameter alias whose clause validates per application.
    ok(
        "comptime Pair[T: Copyable & Movable]: AnyType = Tuple[T, T]\n\ndef main():\n    var pair: Pair[Int] = (1, 2)\n    print(pair[0])\n",
    );
    ok(
        "comptime Pair[T: Copyable & Movable]: AnyType = Tuple[T, T]\ncomptime Second[T: Copyable & Movable]: AnyType = Pair[T]\n\ndef main():\n    var nested: Second[Int] = (4, 5)\n    var wrapped: List[Pair[Int]] = [(1, 2)]\n    print(len(wrapped))\n",
    );
    ok(
        "comptime Boxed[T: Copyable & Movable]: AnyType = List[T]\n\ndef main():\n    var values: Boxed[Int] = [1, 2, 3]\n    print(len(values))\n",
    );
    ok(
        "comptime Guard[n: Int]: AnyType where (n > 0, \"positive only\") = Int\n\ndef main():\n    var guarded: Guard[3] = 7\n    print(guarded)\n",
    );

    // Repeated clauses on the alias validate per application with each
    // clause's own message.
    let TypeError::BadCall { reason, .. } = err(
        "comptime Guard[n: Int]: AnyType where (n > 0, \"positive only\") where (n < 10, \"single digit only\") = Int\n\ndef main():\n    var guarded: Guard[12] = 7\n",
    ) else {
        panic!("expected the second alias clause to reject the application");
    };
    assert_eq!(reason, "constraint failed: single digit only");

    // Bound violations reject at the application like a struct's would.
    assert!(matches!(
        err(
            "struct Token(Movable):\n    var value: Int\n\ncomptime Pair[T: Copyable & Movable]: AnyType = Tuple[T, T]\n\ndef main():\n    var pair: Pair[Token]\n",
        ),
        TypeError::TraitNotSatisfied { .. }
    ));
}

#[test]
fn generic_comptime_aliases_reject_unsupported_shapes() {
    // Wrong arity reports through the shared struct-application contract.
    assert!(matches!(
        err(
            "comptime Pair[T: Copyable & Movable]: AnyType = Tuple[T, T]\n\ndef main():\n    var pair: Pair[Int, Int] = (1, 2)\n",
        ),
        TypeError::WrongTypeArgCount {
            expected: 1,
            got: 2,
            ..
        }
    ));

    // A self-referential body is a recursive reference, as at the pin.
    assert!(matches!(
        err("comptime Loop[T: Copyable & Movable] = Loop[T]\n"),
        TypeError::RecursiveReference(name) if name == "Loop"
    ));

    // Module scope only.
    let TypeError::Unsupported(message) =
        err("def main():\n    comptime Local[T: Copyable & Movable] = Tuple[T, T]\n    print(1)\n")
    else {
        panic!("expected a function-body alias rejection");
    };
    assert_eq!(
        message,
        "a generic comptime alias must be declared at module scope"
    );

    // An origin binder occupies its declared slot of the alias's list, as
    // upstream's generator declares it, so an application binds it there.
    let held = "comptime Held[origin: Origin]: AnyType = Int\n\ndef main():\n";
    check_with_std(&format!(
        "{held}    var held: Held[ImmStaticOrigin] = 1\n    print(held)\n"
    ))
    .expect("an origin argument binds the alias's origin binder");
    let mismatch = check_with_std(&format!("{held}    var held: Held[3] = 1\n"))
        .expect_err("a value does not bind an origin binder");
    assert!(
        matches!(mismatch, TypeError::TypeMismatch { .. }),
        "{mismatch:?}"
    );

    // An alias shares the type namespace with structs.
    assert!(matches!(
        err(
            "struct Pair:\n    var a: Int\n\ncomptime Pair[T: Copyable & Movable]: AnyType = Tuple[T, T]\n",
        ),
        TypeError::Redeclaration(name) if name == "Pair"
    ));

    // A call of the alias's application constructs the type it names.
    ok(
        "comptime Pair[T: Copyable & Movable]: AnyType = Tuple[T, T]\n\ndef main():\n    var pair = Pair[Int](1, 2)\n",
    );
    // A bare alias is a type, which a `var` cannot hold, as at the pin.
    assert!(matches!(
        err(
            "comptime Pair[T: Copyable & Movable]: AnyType = Tuple[T, T]\n\ndef main():\n    var pair = Pair\n",
        ),
        TypeError::DynamicTypeValue(name) if name == "pair"
    ));
}

#[test]
fn a_comptime_body_that_does_not_evaluate_reports_its_unread_name() {
    // The body is evaluated under its binders, as upstream evaluates it: a
    // name it cannot read is an unknown declaration, as at the pin.
    let alias = "comptime U[n: Int] = Int if n > 0 else Undeclared\n\ndef main():\n    var x: U[1] = 1\n    print(x)\n";
    let member = "struct S:\n    comptime U[n: Int] = Int if n > 0 else Undeclared\n\ndef main():\n    var x: S.U[1] = 1\n    print(x)\n";
    for source in [alias, member] {
        let error = check_with_std(source).expect_err("an undeclared branch is rejected");
        assert!(
            matches!(&error, TypeError::UndefinedVariable(name) if name == "Undeclared"),
            "{error:?}"
        );
    }
    // A conditional whose branches are a type and a value is no type and
    // no value, as at the pin.
    let mixed = "comptime U[n: Int] = Int if n > 0 else 3\n\ndef main():\n    var x: U[1] = 1\n    print(x)\n";
    check_with_std(mixed).expect_err("a type branch and a value branch do not unify");
}

#[test]
fn parameterized_comptime_values_bind_at_each_application() {
    // A struct's value member over its pack and its value parameter, read
    // through a symbolic struct argument and by a later member.
    ok(
        "struct S[*values: Int]:\n    comptime get[idx: Int]: Int = Self.values[idx]\n\nstruct P[n: Int]:\n    comptime plus[k: Int] = Self.n + k\n    comptime both = Self.plus[1] * 10\n\ndef shifted[m: Int]() -> Int:\n    return P[m].plus[1]\n\ndef main():\n    print(S[1, 2, 3].get[1])\n    print(P[2].both)\n    print(shifted[5]())\n",
    );
    // An annotated alias over a parameter still open, and an alias over
    // an alias as a struct's parameter argument.
    ok(
        "comptime plus_one[n: Int]: Int = n + 1\ncomptime twice[n: Int] = n * 2\n\n@fieldwise_init\nstruct Arr[n: Int]:\n    pass\n\ndef bumped[k: Int]() -> Int:\n    return plus_one[k]\n\ndef main():\n    var a = Arr[twice[plus_one[1]]]()\n    print(bumped[4]())\n",
    );

    // The annotation converts the body as an alias initializer does.
    assert!(matches!(
        err("comptime bad[n: Int]: Bool = n + 1\n"),
        TypeError::TypeMismatch { expected, found, .. } if expected == "Bool" && found == "Int"
    ));
    // A value member names no type.
    assert!(matches!(
        err(
            "struct S[n: Int]:\n    comptime plus[k: Int]: Int = Self.n + k\n\ndef main():\n    var x: S[1].plus[2] = 3\n",
        ),
        TypeError::TypeMismatch { expected, found, .. } if expected == "a type" && found == "a value"
    ));
    // A value alias's `where` clause holds at every application.
    assert!(matches!(
        err("comptime twice[n: Int] where n > 0 = n * 2\n\ndef main():\n    print(twice[0])\n"),
        TypeError::BadCall { .. }
    ));
    // A trait's parameterized value requirement is a generator a bound
    // reads applied, its conformer's member matched by signature, the
    // parameter's spelling aside.
    ok_std(
        "trait HasGet:\n    comptime get[idx: Int]: Int\n\ntrait HasMore(HasGet):\n    comptime size: Int\n\nstruct S[*values: Int](HasMore):\n    comptime get[i: Int]: Int = Self.values[i]\n    comptime size: Int = 2\n\ndef use[T: HasMore]() -> Int:\n    var total = T.get[idx=0]\n    comptime for i in range(T.size):\n        total += T.get[i]\n    return total\n\ndef main():\n    print(use[S[4, 5]]())\n",
    );
    // A conformer's member of another result type does not witness it.
    assert!(matches!(
        err(
            "trait HasGet:\n    comptime get[idx: Int]: Int\n\nstruct A(HasGet):\n    comptime get[idx: Int]: Bool = True\n",
        ),
        TypeError::TraitComptimeMemberMismatch { member, .. } if member == "get"
    ));
    // Read through a bound unapplied, the requirement is a generator,
    // which is not `Writable`.
    assert!(matches!(
        err(
            "trait HasGet:\n    comptime get[idx: Int]: Int\n\ndef use[T: HasGet]():\n    print(T.get)\n",
        ),
        TypeError::BadCall { reason, .. } if reason.contains("'__generator_type[idx: Int] Int' does not conform to trait 'Writable'")
    ));
}

#[test]
fn bool_bodied_comptime_aliases_are_predicates() {
    // A predicate alias applies in a def where clause, regardless of the
    // declaration order between the alias and its consumer (aliases
    // pre-register like struct shells).
    ok(
        "comptime IsCopy[T: AnyType] = conforms_to(T, Copyable)\n\ndef pick[T: Copyable](value: T) -> T where IsCopy[T]:\n    return value.copy()\n\ndef main():\n    print(pick(1))\n",
    );
    // A predicate alias may expand an earlier one, mix with the builtin
    // IsTrivially* predicates, and gate a conditional conformance (the
    // `comptime if` position is exercised by the corpus fixture, since the
    // elaborator prunes those branches before checking).
    ok(
        "comptime IsCopy[T: AnyType] = conforms_to(T, Copyable) and IsTriviallyCopyable[T]\ncomptime StillCopy[T: AnyType] = IsCopy[T]\n\nstruct Wrap[T: Copyable & Deinitable & Movable](Copyable where StillCopy[T], Deinitable, Movable):\n    var item: Self.T\n\n    def __init__(out self, var item: Self.T):\n        self.item = item^\n\ndef dup[T: Copyable](value: T) -> T:\n    return value.copy()\n\ndef main():\n    var doubled = dup(Wrap(7))\n    print(doubled.item)\n",
    );

    // A body referencing an undeclared name rejects at declaration rather
    // than evaluating false at some application, naming the name, as the
    // pin's "use of unknown declaration" does.
    assert_eq!(
        err("comptime IsCopy[T: AnyType] = conforms_to(U, Copyable)\n"),
        TypeError::UndefinedVariable("U".into())
    );

    // `.values` projects a pack, so over a parameter that is not one the
    // body rejects at its declaration, as at the pin.
    let TypeError::Unsupported(message) =
        err("comptime AllCopy[T: AnyType] = conforms_to(T.values, Copyable)\n")
    else {
        panic!("expected a pack-projection rejection");
    };
    assert_eq!(message, "expected a type or param_list operand");

    // A bound beyond `AnyType` is the alias's own parameter bound, as at
    // the pin.
    ok_std(
        "comptime IsCopy[T: Movable] = conforms_to(T, Copyable)\n\ndef main():\n    print(IsCopy[Int])\n",
    );

    // A module's own declaration shadows the prelude's `IsTriviallyCopyable`,
    // as at the pin.
    ok_std(
        "comptime IsTriviallyCopyable[T: AnyType] = conforms_to(T, Copyable)\n\ndef main():\n    print(IsTriviallyCopyable[Int])\n",
    );
}

#[test]
fn typelist_vocabulary_lowers_into_the_constraint_algebra() {
    // The pack adapter compiles to the same pack-constraint forms as
    // `conforms_to(Ts.values, Trait)`; `length`/`size` are Int operands.
    ok_std(
        "comptime IsSmall[T: AnyType] = IsTriviallyCopyable[T]\n\ndef all_copyable[*Ts: Movable](values: Tuple[*Ts]) -> Int where TypeList[Ts.values]().all_conforms_to[Copyable]():\n    return len(values)\n\ndef all_small[*Ts: Movable](values: Tuple[*Ts]) -> Int where TypeList[Ts.values]().all[IsSmall]():\n    return len(values)\n\ndef has_int[*Ts: Movable](values: Tuple[*Ts]) -> Bool where TypeList[Ts.values]().contains[Int]():\n    return True\n\ndef pair_only[*Ts: Movable](values: Tuple[*Ts]) -> Int where TypeList[Ts.values]().length == 2:\n    return len(values)\n\ndef main():\n    print(1)\n",
    );

    // A concrete `of` list (the bundled `TypeList.of` alias) folds eagerly:
    // a failing proposition rejects the application through the ordinary
    // constraint diagnostic.
    let e = err_std(
        "def gated(x: Int) -> Int where TypeList.of[Trait=AnyType, Int]().contains[Bool]():\n    return x\n\ndef main():\n    print(gated(1))\n",
    );
    assert!(matches!(e, TypeError::BadCall { .. }), "got {e:?}");

    // Upstream removed the deprecated `size` alias of `length` (2026-08);
    // only `length` is a TypeList operand now.
    ok_std(
        "def sized(x: Int) -> Int where TypeList.of[Trait=AnyType, Int, Bool]().length == 2:\n    return x\n\ndef main():\n    print(sized(3))\n",
    );
    assert!(
        check_with_std(
            "def sized(x: Int) -> Int where TypeList.of[Trait=AnyType, Int, Bool]().size == 2:\n    return x\n\ndef main():\n    print(sized(3))\n",
        )
        .is_err()
    );
}

#[test]
fn function_typed_keyword_variadics_keep_their_collector_role() {
    ok(
        "def count(var **options: Int) -> Int:\n    return 2\n\ndef main():\n    var callback: def(var **options: Int) thin -> Int = count\n    var result = callback(first=1, second=2)\n",
    );
}

#[test]
fn a_callable_bound_collects_keywords_as_its_function_does() {
    let source = |bound: &str| {
        format!(
            "def count(var **options: Int) -> Int:\n    return len(options)\n\ndef apply[F: def({bound}) -> Int](f: F) -> Int:\n    return f(first=1, second=2)\n\ndef main():\n    print(apply(count))\n"
        )
    };
    ok_std(&source("var **options: Int"));
    err_std(&source("var **options: String"));
    err_std(&source("first: Int, second: Int"));
}

#[test]
fn a_subscript_through_a_keyword_collecting_accessor_is_unsupported() {
    let structure = "struct S:\n    def __init__(out self):\n        pass\n\n    def __getitem__(self, i: Int, var **kw: Int) -> Int:\n        return i + len(kw)\n\n";
    let setter = "struct W:\n    def __init__(out self):\n        pass\n\n    def __getitem__(self, i: Int) -> Int:\n        return i\n\n    def __setitem__(mut self, i: Int, value: Int, var **kw: Int):\n        pass\n\n";
    let bound = "trait Row:\n    def __getitem__(self, i: Int, var **kw: Int) -> Int:\n        ...\n\ndef read[T: Row](row: T) -> Int:\n";
    for (source, accessor) in [
        (
            format!("{structure}def main():\n    print(S()[1, a=2])\n"),
            "__getitem__",
        ),
        (
            format!("{structure}def main():\n    print(S()[1])\n"),
            "__getitem__",
        ),
        (
            format!("{setter}def main():\n    var w = W()\n    w[1] = 3\n"),
            "__setitem__",
        ),
        (
            format!("{bound}    return row[1, a=2]\n\ndef main():\n    pass\n"),
            "__getitem__",
        ),
    ] {
        let error = err_std(&source);
        assert!(
            matches!(&error, TypeError::Unsupported(message)
                if message.contains(&format!("through an '{accessor}' collecting '**kwargs'"))),
            "{source}: {error:?}"
        );
    }
    ok_std(&format!(
        "{structure}def main():\n    print(S().__getitem__(1, a=2))\n"
    ));
    ok_std(&format!(
        "{bound}    return row.__getitem__(1, a=2)\n\ndef main():\n    pass\n"
    ));
}

// --- Lambda expressions ---

#[test]
fn accepts_thin_lambda_bindings_and_calls() {
    // `{}` and an omitted list with no free variables are both thin.
    ok_std(
        "def main():\n    var f: def(x: Int) thin -> Int = lambda (x: Int) {} -> Int: x * 2\n    var r: Int = f(21)\n",
    );
    ok_std(
        "def main():\n    var f: def(x: Int) thin -> Int = lambda (x: Int) -> Int: x + 1\n    var r: Int = f(1)\n",
    );
    ok_std("def main():\n    var f: def() thin -> Int = lambda -> Int: 42\n    var r: Int = f()\n");
    ok_std("def main():\n    var f: def() thin = lambda: None\n    f()\n");
}

#[test]
fn lambda_with_explicit_capture_all_is_a_closure_even_without_captures() {
    // `{imm}` is an explicit capture convention: the lambda is a closure and
    // cannot bind to an unqualified `def(...)` contract.
    let error = err_std(
        "def main():\n    var f: def(x: Int) thin -> Int = lambda (x: Int) {imm} -> Int: x + 1\n    var r: Int = f(1)\n",
    );
    assert!(
        matches!(&error, TypeError::TypeMismatch { found, .. } if found == "def(x: Int) -> Int"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn lambda_omitted_capture_list_imm_captures_free_variables() {
    // The free variable makes the lambda capturing; the imm capture is
    // implicit, so an `F: def(...)` binder accepts its storage...
    ok_std(
        "def apply[F: def(x: Int) -> Int](f: F, v: Int) -> Int:\n    return f(v)\n\ndef main():\n    var z = 10\n    var r: Int = apply(lambda (x: Int) -> Int: x + z, 5)\n",
    );
    // ...and a thin contract rejects it, naming the closure's type as the
    // pin does (`def(x: Int) -> Int`).
    let error = err_std(
        "def main():\n    var z = 10\n    var f: def(x: Int) thin -> Int = lambda (x: Int) -> Int: x + z\n    var r: Int = f(5)\n",
    );
    assert!(
        matches!(&error, TypeError::TypeMismatch { found, .. } if found == "def(x: Int) -> Int"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn lambda_in_a_method_parameter_default_is_rejected_contextually() {
    let error = err(
        "struct Box[n: Int]:\n    def __init__(out self):\n        pass\n\n    def show(self, f: def() thin -> Int = lambda {} -> Int: Self.n) -> Int:\n        return f()\n",
    );
    assert!(
        matches!(&error, TypeError::Unsupported(message) if message == "lambda expressions in parameter default values"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn lambda_omitted_return_type_is_fixed_none() {
    let error = err_std("def main():\n    var f: def() thin = lambda: 1 + 1\n    f()\n");
    assert!(
        matches!(
            &error,
            TypeError::TypeMismatch { expected, context, .. }
                if expected == "None" && context.contains("fixed to 'None'")
        ),
        "unexpected error: {error:?}"
    );
}

#[test]
fn lambda_empty_capture_list_rejects_free_variables() {
    let error = err(
        "def main():\n    var z = 10\n    var f: def(x: Int) thin -> Int = lambda (x: Int) {} -> Int: x + z\n    var r: Int = f(5)\n",
    );
    assert!(
        matches!(
            &error,
            TypeError::Unsupported(msg)
                if msg.contains("could not infer capture convention for 'z'")
        ),
        "unexpected error: {error:?}"
    );
}

#[test]
fn lambda_mut_capture_requires_a_mutable_binding() {
    // A function parameter is immutable; `{mut seed}` must reject.
    let error = err("def run(seed: Int) -> Int:\n    return (lambda {mut seed} -> Int: seed)()\n");
    assert!(
        matches!(&error, TypeError::ImmutableBinding(name) if name == "seed"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn lambda_in_a_parameter_default_is_rejected_contextually() {
    let error = err(
        "def hof(f: def() -> Int = lambda -> Int: 1) -> Int:\n    return f()\n\ndef main():\n    var r: Int = hof()\n",
    );
    assert!(
        matches!(
            &error,
            TypeError::Unsupported(msg) if msg.contains("parameter default")
        ),
        "unexpected error: {error:?}"
    );
}

#[test]
fn leading_dot_parameter_default_needs_a_type_with_members() {
    let error = err("def f[n: Int = .x]() -> Int:\n    return n\n");
    assert!(
        matches!(&error, TypeError::ContextualMember { member, .. } if member == "x"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn comptime_for_over_a_struct_field_is_dynamic() {
    let error = err_std(
        "struct Row[n: Int](ImplicitlyCopyable):\n    var x: Int\n    def __init__(out self, x: Int):\n        self.x = x\n\ndef f(r: Row) -> Int:\n    var c = 0\n    comptime for i in range(r.x):\n        c += 1\n    return c\n",
    );
    assert!(
        error.to_string().contains("dynamic value in 'for'"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn generic_lambda_is_a_closure() {
    // A lambda-owned parameter list makes it a capturing generator, which a
    // thin `def(...)` contract cannot take.
    let error = err_std(
        "def main():\n    var f: def(x: Int) thin -> Int = lambda [N: Int](x: Int) {} -> Int: x + N\n    var r: Int = f(1)\n",
    );
    assert!(
        matches!(&error, TypeError::GeneratorConversion { found, .. } if found.contains("capturing")),
        "unexpected error: {error:?}"
    );
}

/// The receivers of every `__call__` method call `checked` holds, as the
/// operation each receiver node performs.
fn call_method_receivers(
    checked: &mojito::checked::CheckedProgram,
) -> Vec<&mojito::checked::CheckedOp> {
    checked
        .expressions()
        .iter()
        .filter_map(|expression| match &expression.op {
            mojito::checked::CheckedOp::MethodCall { object, method, .. }
                if method == "__call__" =>
            {
                checked
                    .expression(checked.tables().held(*object))
                    .map(|object| &object.op)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn bare_element_call_on_a_struct_element_is_its_call_method() {
    // `c[0](3)` over a struct element is upstream's `c[0].__call__(3)`.
    let source = "@fieldwise_init\nstruct Doubler(def(Int) -> Int, ImplicitlyCopyable):\n    var gain: Int\n    def __call__(self, x: Int) -> Int:\n        return x * self.gain\n\n@fieldwise_init\nstruct Container(Copyable):\n    var first: Doubler\n    def __getitem__(self, index: Int) -> Doubler:\n        return self.first\n\ndef main():\n    var c: Container = Container(Doubler(2))\n    print(c[0](3))\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    let receivers = call_method_receivers(checked);
    assert!(
        matches!(
            receivers.as_slice(),
            [mojito::checked::CheckedOp::Index { .. }]
        ),
        "{receivers:#?}"
    );
}

#[test]
fn member_base_and_multi_index_element_calls_are_call_methods() {
    let source = "@fieldwise_init\nstruct Doubler(def(Int) -> Int, ImplicitlyCopyable):\n    var gain: Int\n    def __call__(self, x: Int) -> Int:\n        return x * self.gain\n\n@fieldwise_init\nstruct Container(Copyable):\n    var first: Doubler\n    def __getitem__(self, index: Int) -> Doubler:\n        return self.first\n\n@fieldwise_init\nstruct Holder(Copyable):\n    var inner: Container\n\n@fieldwise_init\nstruct Grid(Copyable):\n    var first: Doubler\n    def __getitem__(self, row: Int, column: Int) -> Doubler:\n        return self.first\n\ndef main():\n    var h: Holder = Holder(Container(Doubler(2)))\n    print(h.inner[0](3))\n    var g: Grid = Grid(Doubler(3))\n    print(g[1, 1](4))\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    let receivers = call_method_receivers(checked);
    assert_eq!(receivers.len(), 2, "{receivers:#?}");
    assert!(
        receivers
            .iter()
            .any(|op| matches!(op, mojito::checked::CheckedOp::Index { .. }))
    );
    assert!(
        receivers
            .iter()
            .any(|op| matches!(op, mojito::checked::CheckedOp::MultiIndex { .. }))
    );
}

#[test]
fn bare_element_call_on_a_function_value_is_the_element_read_invoked() {
    // `fns[0](5)` over function values is `(fns[0])(5)`: the invocation of
    // the subscript read.
    let source = "def double(x: Int) -> Int:\n    return x * 2\n\ndef main():\n    var fns = [double, double]\n    print(fns[0](5))\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    let callees: Vec<_> = checked
        .expressions()
        .iter()
        .filter_map(|expression| match &expression.op {
            mojito::checked::CheckedOp::Invoke { callee, .. } => checked
                .expression(checked.tables().held(*callee))
                .map(|callee| &callee.op),
            _ => None,
        })
        .collect();
    assert!(
        matches!(
            callees.as_slice(),
            [mojito::checked::CheckedOp::Index { .. }]
        ),
        "{callees:#?}"
    );
}

#[test]
fn element_call_shapes_that_stay_rejected() {
    // A non-callable element names the element type, not the container.
    let source = "@fieldwise_init\nstruct Box(Copyable):\n    var value: Int\n    def __getitem__(self, index: Int) -> Int:\n        return self.value\n\ndef main():\n    var b: Box = Box(1)\n    print(b[0](3))\n";
    let error = checked_with_std(source).expect_err("non-callable element");
    assert!(
        matches!(&error, TypeError::NotCallable { ty, .. } if ty == "Int"),
        "{error:?}"
    );
    // Type brackets over an indexable value reject the index's type, as at
    // the pin ("invalid call to '__getitem__'").
    let source = "@fieldwise_init\nstruct Doubler(def(Int) -> Int, ImplicitlyCopyable):\n    var gain: Int\n    def __call__(self, x: Int) -> Int:\n        return x * self.gain\n\n@fieldwise_init\nstruct Container(Copyable):\n    var first: Doubler\n    def __getitem__(self, index: Int) -> Doubler:\n        return self.first\n\ndef main():\n    var c: Container = Container(Doubler(2))\n    print(c[Int](3))\n";
    let error = checked_with_std(source).expect_err("type brackets");
    assert!(
        matches!(&error, TypeError::BadCall { func, .. } if func == "__getitem__"),
        "{error:?}"
    );
    // Generic-function parameter application is untouched.
    let source = "def pick[T: Copyable](value: T) -> T:\n    return value.copy()\n\ndef main():\n    print(pick[Int](7))\n";
    checked_with_std(source).expect("generic parameter application");
}

// --- Owned-`var` transfer convention ---

#[test]
fn binary_operator_var_operand_requires_explicit_transfer() {
    // A dunder's `var` operand is its method call's owned argument: a place
    // of a Copyable-only type must be transferred (or explicitly copied).
    let declarations = "@fieldwise_init\nstruct Bag(Copyable, Movable):\n    var items: List[Int]\n\n    def __add__(self, var other: Self) -> Self:\n        return other^\n\n";
    let rejected = err(&format!(
        "{declarations}def main():\n    var p = Bag(List[Int]())\n    var q = Bag(List[Int]())\n    var r = p + q\n"
    ));
    assert!(
        matches!(&rejected, TypeError::ImplicitCopy { context, transferable: true, .. } if context == "argument 1 to method '__add__'"),
        "got {rejected:?}"
    );
    ok(&format!(
        "{declarations}def main():\n    var p = Bag(List[Int]())\n    var q = Bag(List[Int]())\n    var r = p + q^\n"
    ));
}

#[test]
fn implicit_copy_diagnostic_notes_follow_the_source_binding() {
    // An immutable parameter cannot be transferred, so its diagnostic carries
    // only the `.copy()` note; a `var` parameter may be transferred.
    let declarations = "@fieldwise_init\nstruct Holder:\n    var items: List[Int]\n\n";
    let immutable = err(&format!(
        "{declarations}def store(mut holder: Holder, value: List[Int]):\n    holder.items = value\n"
    ));
    assert!(
        matches!(
            &immutable,
            TypeError::ImplicitCopy {
                transferable: false,
                copyable: true,
                ..
            }
        ),
        "got {immutable:?}"
    );
    assert!(!immutable.to_string().contains("transferring"));
    let owned = err(&format!(
        "{declarations}def store(mut holder: Holder, var value: List[Int]):\n    holder.items = value\n"
    ));
    assert!(
        matches!(
            &owned,
            TypeError::ImplicitCopy {
                transferable: true,
                copyable: true,
                ..
            }
        ),
        "got {owned:?}"
    );
    assert!(
        owned
            .to_string()
            .contains("transferring the value with '^'")
    );
}

#[test]
fn implicitly_copyable_refining_bounds_permit_place_copies() {
    // `TrivialRegisterPassable` refines `ImplicitlyCopyable`; a plain
    // `Copyable` bound does not permit the implicit copy.
    ok_std(
        "def dup[T: TrivialRegisterPassable](x: T) -> T:\n    var y: T = x\n    return y\n\nvar n: Int = dup(5)\n",
    );
    // The local copy of a non-`Deinitable` `T` must still be consumed
    // (upstream rejects `return y` there as abandonment).
    ok(
        "def dup[T: ImplicitlyCopyable](x: T) -> T:\n    var y: T = x\n    return y^\n\nvar n: Int = dup(5)\n",
    );
    assert!(matches!(
        err(
            "def dup[T: Copyable](x: T) -> T:\n    var y: T = x\n    return y^\n\nvar n: Int = dup(5)\n"
        ),
        TypeError::ImplicitCopy { .. }
    ));
}

#[test]
fn implicitly_copyable_struct_may_declare_an_explicit_copy_initializer() {
    // Upstream `String` is ImplicitlyCopyable with a hand-written copy
    // initializer; the explicit initializer is the conformance, so the
    // fieldwise all-ImplicitlyCopyable rule applies only without one.
    ok(
        "struct S(ImplicitlyCopyable):\n    var items: List[Int]\n\n    def __init__(out self):\n        self.items = List[Int]()\n\n    def __init__(out self, *, copy: Self):\n        self.items = List[Int]()\n\ndef main():\n    var a = S()\n    var b = a\n    print(len(b.items))\n",
    );
    assert!(matches!(
        err(
            "struct S(ImplicitlyCopyable):\n    var items: List[Int]\n\n    def __init__(out self):\n        self.items = List[Int]()\n\ndef main():\n    var a = S()\n    var b = a\n"
        ),
        TypeError::TraitNotSatisfied { .. }
    ));
}

#[test]
fn rejected_overload_candidates_leave_no_place_copy_marks() {
    // Speculative overload checking restores the copy-mark side table: the
    // rejected consuming candidate must not leave `p` marked as an implicit
    // place copy once the borrowing overload is selected.
    let source = "@fieldwise_init\nstruct P(ImplicitlyCopyable):\n    var x: Int\n\ndef f(var value: P, extra: Int) -> Int:\n    return extra\n\ndef f(value: P) -> Int:\n    return value.x\n\ndef main():\n    var p = P(1)\n    print(f(p))\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    let tables = checked.tables();
    let marked = own_expressions(checked).any(|expression| {
        matches!(
            &expression.op,
            mojito::checked::CheckedOp::Implicit {
                op: mojito::checked::ImplicitOp::Copy,
                operand,
            } if tables.expression(*operand).is_some_and(|operand| matches!(
                &operand.op,
                mojito::checked::CheckedOp::Identifier(name, _) if name == "p"
            ))
        )
    });
    assert!(!marked, "the rejected candidate's copy mark leaked");
}

#[test]
fn variant_storage_is_compiler_private() {
    // `__VariantStorage[*Ts]` is the self-hosted `Variant`'s storage field:
    // reachable only from bundled standard-library sources, in both the
    // construction and the annotation spelling.
    for source in [
        "def main():\n    var storage = __VariantStorage[Int, String](1)\n",
        "def main():\n    var storage: __VariantStorage[Int, String] = __VariantStorage[Int, String](1)\n",
    ] {
        assert!(matches!(
            err(source),
            TypeError::Unsupported(message) if message.contains("compiler-private storage")
        ));
    }
}

#[test]
fn accepts_self_qualified_value_parameter_in_a_struct_alias() {
    // `Self.length` names the enclosing struct's own value parameter inside
    // its aliases (upstream's required spelling); a field or a type slot in
    // that position still rejects.
    ok(
        "struct Counter[length: Int](Copyable, Movable):\n    comptime Alias[iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]] = Counter[Self.length]\n    comptime Plain = Counter[Self.length]\n    var index: Int\n\n    def __init__(out self):\n        self.index = 0\n",
    );
    let e = err(
        "struct Counter[length: Int](Copyable, Movable):\n    comptime Alias = Counter[Self.index]\n    var index: Int\n\n    def __init__(out self):\n        self.index = 0\n",
    );
    assert!(
        e.to_string().contains(
            "cannot access instance field 'index' without an instance of 'Counter[length]'"
        ),
        "got {e:?}"
    );
    let e = err(
        "struct P[T: AnyType, n: Int](Copyable, Movable):\n    comptime Alias = P[Self.n, Self.n]\n    var index: Int\n\n    def __init__(out self):\n        self.index = 0\n",
    );
    assert!(e.to_string().contains("'T'"), "got {e:?}");
}

#[test]
fn rejects_bare_struct_parameter_spellings() {
    // Inside a struct body the struct's own parameters are `Self.T` /
    // `Self.n`; a bare `T` field type or a bare `n` bracket slot reports
    // upstream's `use 'Self.n'` error.
    let e = err_std(
        "struct Box[T: Copyable & Movable & Deinitable]:\n    var value: T\n\n    def __init__(out self, var value: Self.T):\n        self.value = value^\n",
    );
    assert!(
        matches!(e, TypeError::UnqualifiedStructParam(ref name) if name == "T"),
        "got {e:?}"
    );
    let e = err_std(
        "struct Counter[length: Int]:\n    var i: Int\n\n    def __init__(out self):\n        self.i = 0\n\n    def fresh(self) -> Int:\n        var other = Counter[length]()\n        return other.i\n",
    );
    assert!(
        e.to_string()
            .contains("unqualified access to struct parameter 'length'; use 'Self.length' instead"),
        "got {e:?}"
    );
    ok_std(
        "struct Counter[length: Int]:\n    var i: Int\n\n    def __init__(out self):\n        self.i = 0\n\n    def fresh(self) -> Int:\n        var other = Counter[Self.length]()\n        return other.i + Self.length\n",
    );
}

#[test]
fn bare_parameter_fields_need_a_deinitable_bound() {
    // A field typed by a bare struct type parameter needs a
    // `Deinitable`-proving bound, or a (conditional) `Deinitable`
    // conformance on the struct that discharges it.
    let body = "    var value: Self.T\n\n    def __init__(out self, var value: Self.T):\n        self.value = value^\n";
    let e = err(&format!("struct Box[T: Copyable & Movable]:\n{body}"));
    assert!(
        matches!(e, TypeError::FieldNotDeinitable { ref field, ref ty } if field == "value" && ty == "T"),
        "got {e:?}"
    );
    let e = err(&format!("struct Box[T: Copyable]:\n{body}"));
    assert!(
        matches!(e, TypeError::FieldNotDeinitable { .. }),
        "got {e:?}"
    );
    ok(&format!("struct Box[T: Copyable & Deinitable]:\n{body}"));
    ok(&format!(
        "struct Box[T: Copyable & Movable](Deinitable where conforms_to(T, Deinitable)):\n{body}"
    ));
}

#[test]
fn sole_candidate_violated_where_clause_names_the_clause() {
    // A message-less `where` clause that is false for the only candidate
    // reports upstream's violated-constraint note with the clause spelled
    // out; a `(condition, \"message\")` clause keeps its message.
    let e = err(
        "struct Plain:\n    var v: Int\n\n    def __init__(out self):\n        self.v = 0\n\nstruct Box[T: AnyType]:\n    var n: Int\n\n    def __init__(out self):\n        self.n = 0\n\n    def show(self) -> Int where conforms_to(Self.T, Copyable):\n        return self.n\n\ndef main():\n    var b = Box[Plain]()\n    print(b.show())\n",
    );
    assert_eq!(
        e.to_string(),
        "invalid call to 'show': violated constraint; constraint declared here evaluated to False, expected 'conforms_to(T, Copyable)'"
    );
}

#[test]
fn where_clauses_refine_method_signatures() {
    // A method's `where` clause refines its own signature: a return type the
    // receiver's bare bounds do not admit checks under the clause and rejects
    // without it. (The comptime-alias twin needs the linked prelude's
    // `Iterable`; see comptime_test.)
    let need = "struct Need[T: Copyable & Movable & Deinitable](Copyable, Movable):\n    var v: Self.T\n\n    def __init__(out self, var v: Self.T):\n        self.v = v^\n\n";
    ok(&format!(
        "{need}struct Bag[T: Movable & Deinitable](Movable):\n    var v: Self.T\n\n    def __init__(out self, var v: Self.T):\n        self.v = v^\n\n    def make(self) -> Need[Self.T] where conforms_to(Self.T, Copyable) and conforms_to(Self.T, Movable):\n        return Need[Self.T](self.v.copy())\n"
    ));
    let e = err(&format!(
        "{need}struct Bag[T: Movable & Deinitable](Movable):\n    var v: Self.T\n\n    def __init__(out self, var v: Self.T):\n        self.v = v^\n\n    def make(self) -> Need[Self.T]:\n        return Need[Self.T](self.v^)\n"
    ));
    assert!(
        matches!(&e, TypeError::TraitNotSatisfied { trait_name, .. } if trait_name == "Copyable"),
        "got {e:?}"
    );
}

#[test]
fn with_statement_desugars_by_manager_shape() {
    // A plain `__exit__` manager, an enter-only (consuming) manager, and two
    // sequential blocks binding the same `as` name all check; the `as` name
    // is scoped to its block.
    let plain = "struct M:\n    def __init__(out self):\n        pass\n\n    def __enter__(self) -> Int:\n        return 1\n\n    def __exit__(self):\n        pass\n\n";
    let owning = "struct G(Movable):\n    def __init__(out self):\n        pass\n\n    def __enter__(var self) -> Self:\n        return self^\n\n";
    ok_std(&format!(
        "{plain}{owning}def main():\n    with M() as f:\n        print(f)\n    with M() as f:\n        print(f)\n    with G() as g:\n        print(1)\n    with G():\n        print(2)\n    with M() as a, M() as b:\n        print(a + b)\n"
    ));
    let e = err_std(&format!(
        "{plain}def main():\n    with M() as f:\n        print(f)\n    print(f)\n"
    ));
    assert!(
        matches!(&e, TypeError::UndefinedVariable(name) if name == "f"),
        "got {e:?}"
    );
}

#[test]
fn with_statement_rejects_managers_outside_the_protocol() {
    // The pinned Mojo's diagnostics: no `__enter__`; an error-taking
    // `__exit__` without the plain one; a consuming `__enter__` beside an
    // `__exit__`.
    let e = err(
        "struct N:\n    def __init__(out self):\n        pass\n\n    def __exit__(self):\n        pass\n\ndef main():\n    with N() as f:\n        print(1)\n",
    );
    assert_eq!(
        e.to_string(),
        "'N' does not implement the '__enter__' method"
    );
    let e = err(
        "struct E:\n    def __init__(out self):\n        pass\n\n    def __enter__(self) -> Int:\n        return 1\n\n    def __exit__(self, err: Error) -> Bool:\n        return True\n\ndef main() raises:\n    with E() as f:\n        print(f)\n",
    );
    assert_eq!(
        e.to_string(),
        "invalid call to '__exit__': missing required argument: 'err'"
    );
    let e = err(
        "struct B(Movable):\n    def __init__(out self):\n        pass\n\n    def __enter__(var self) -> Self:\n        return self^\n\n    def __exit__(self):\n        pass\n\ndef main():\n    with B() as f:\n        print(1)\n",
    );
    assert_eq!(
        e.to_string(),
        "context manager of type 'B' defines a consuming __enter__ method as well as an __exit__ method; either remove 'var' from its '__enter__' method or remove the '__exit__' method"
    );
}

#[test]
fn print_keywords_are_checked() {
    ok("def main():\n    print(1, 2, sep=\"-\", end=\"\", flush=True)\n");
    let e = err("def main():\n    print(1, foo=2)\n");
    assert_eq!(
        e.to_string(),
        "invalid call to 'print': unexpected keyword argument 'foo'"
    );
    let e = err("def main():\n    print(1, sep=3)\n");
    assert!(
        matches!(&e, TypeError::BadCall { reason, .. }
            if reason.starts_with("value passed to 'sep' cannot be converted from 'IntLiteral[3]'")),
        "got {e:?}"
    );
    let e = err("def main():\n    print(1, file=2)\n");
    assert!(
        matches!(&e, TypeError::BadCall { reason, .. }
            if reason.starts_with("value passed to 'file' cannot be converted from 'IntLiteral[2]'")
                && reason.contains("BorrowedFileDescriptor")),
        "got {e:?}"
    );
}

#[test]
fn collector_position_distinguishes_overloads() {
    ok_std(
        "def pos[*Ts: Writable](a: Int, *rest: *Ts) -> Int:\n    return 1\n\n\
         def pos[*Ts: Writable](*rest: *Ts, a: Int) -> Int:\n    return 2\n",
    );
    let e = err_std(
        "def pos[*Ts: Writable](a: Int, *rest: *Ts) -> Int:\n    return 1\n\n\
         def pos[*Ts: Writable](a: Int, *others: *Ts) -> Int:\n    return 2\n",
    );
    assert_eq!(e, TypeError::Redeclaration("pos".into()));
}

#[test]
fn validation_rejects_a_missing_member_of_a_value_keyed_struct() {
    // A struct-value-keyed struct is a generator whose members validation
    // types with the key symbolic: a member it does not declare is rejected
    // in the arm the instance takes, as at the pin.
    let source = "@fieldwise_init\nstruct Extent(ImplicitlyCopyable, Movable):\n    var rows: Int\n\nstruct Tagged[e: Extent](ImplicitlyCopyable, Movable):\n    var scale: Int\n\n    def __init__(out self, scale: Int):\n        self.scale = scale\n\ndef first[flag: Bool]() -> Int:\n    comptime if flag:\n        var t = Tagged[Extent(2)](1)\n        return t.rows()\n    else:\n        return 2\n\ndef second[flag: Bool]() -> Int:\n    comptime if flag:\n        return 1\n    else:\n        return 2\n\ndef main():\n    print(first[True]())\n    print(second[False]())\n";
    let error = check_once(source, "missing_member.mojo").expect_err("`Tagged` declares no `rows`");
    assert!(
        matches!(
            &error,
            TypeError::NoSuchMethod { object_type, method }
                if object_type == "Tagged[Extent(2)]" && method == "rows"
        ),
        "{error:?}"
    );

    // `Tuple(1, "one")` types, the run reaches a verdict, and the invalid
    // untaken arm beside it is reported.
    let complete = "def first[flag: Bool]() -> Int:\n    comptime if flag:\n        var pair = Tuple(1, \"one\")\n        return 1\n    else:\n        return 2\n\ndef second[flag: Bool]() -> Int:\n    comptime if flag:\n        return 1\n    else:\n        return 2\n\ndef main():\n    print(first[True]())\n    print(second[False]())\n";
    check_once(complete, "complete_validation.mojo").expect("check");

    let invalid = complete.replace(
        "        return 2\n\ndef main",
        "        return \"two\"\n\ndef main",
    );
    let error = check_once(&invalid, "invalid_beside_tuple.mojo")
        .expect_err("the untaken arm of `second` is invalid");
    assert!(
        error
            .to_string()
            .contains("expected Int, found StringLiteral"),
        "{error}"
    );
}

#[test]
fn dtype_keyed_struct_validates_beside_an_invalid_arm() {
    // A `DType`-keyed struct is no shell: its `Scalar[Self.dt]` signature
    // registers with the lane symbolic, `Vec[DType.float64](1.5)` closes it,
    // the run reaches a verdict, and the invalid untaken arm beside it is
    // reported.
    let source = "struct Vec[dt: DType](Movable):\n    var x: Scalar[Self.dt]\n\n    def __init__(out self, x: Scalar[Self.dt]):\n        self.x = x\n\ndef first[flag: Bool]() -> Int:\n    comptime if flag:\n        var v = Vec[DType.float64](1.5)\n        return 1\n    else:\n        return 2\n\ndef second[flag: Bool]() -> Int:\n    comptime if flag:\n        return 1\n    else:\n        return 2\n\ndef main():\n    print(first[True]())\n    print(second[False]())\n";
    check_once(source, "dtype_validation.mojo").expect("check");

    let invalid = source.replace(
        "        return 2\n\ndef main",
        "        return \"two\"\n\ndef main",
    );
    let error = check_once(&invalid, "invalid_beside_dtype.mojo")
        .expect_err("the untaken arm of `second` is invalid");
    assert!(
        error
            .to_string()
            .contains("expected Int, found StringLiteral"),
        "{error}"
    );
}

#[test]
fn a_reflection_body_is_validated_without_instantiation() {
    // `reflect[T].field_count()` is a compile-time `Int` while `T` is
    // symbolic, so the untaken arm is judged from the template.
    let source = "def field_count[T: AnyType]() -> Int:\n    comptime if reflect[T].field_count() == 2:\n        return 2\n    else:\n        var x: Int = \"oops\"\n        return 0\n\ndef main():\n    print(1)\n";
    let error =
        check_once(source, "reflection_untaken.mojo").expect_err("the untaken arm is invalid");
    assert!(
        error
            .to_string()
            .contains("expected Int, found StringLiteral"),
        "{error}"
    );
}

#[test]
fn a_reflected_field_reference_selects_a_field_of_a_struct() {
    // `field_ref[idx](s)` checks over a struct at an index in range; a
    // closed index past the fields, where the pin crashes, and a subject
    // that is not a struct (a scalar's MLIR storage type) are rejected
    // explicitly.
    let header = "@fieldwise_init\nstruct P(Copyable):\n    var x: Int\n    var y: Int\n\ndef main():\n    var p = P(3, 4)\n";
    check_once(
        &format!("{header}    print(reflect[P].field_ref[1](p))\n"),
        "field_ref_in_range.mojo",
    )
    .expect("an index in range checks");
    let error = check_once(
        &format!("{header}    var n = reflect[P].field_ref[2](p)\n"),
        "field_ref_out_of_range.mojo",
    )
    .expect_err("an index past the fields is rejected");
    assert!(
        error
            .to_string()
            .contains("field index 2 is out of range for 'P' with 2 fields"),
        "{error}"
    );
    let error = check_once(
        "def main():\n    comptime T = reflect[Int].field[\"_mlir_value\"].T\n    var x = 3\n    var n = reflect[T].field_ref[0](x)\n",
        "field_ref_mlir_type.mojo",
    )
    .expect_err("an MLIR type subject is rejected");
    assert!(error.to_string().contains("not a struct"), "{error}");
}

#[test]
fn a_non_bool_comptime_condition_converts_through_its_bool() {
    // An integer leaf is its `Bool(x)`, `x != 0`, and a float expression or
    // a bare float name the function lifted for its conversion, which reads
    // the name's parameter value beside the condition's record.
    let converted = "def g[n: Int, y: Float64]():\n    comptime if n:\n        print(1)\n    comptime if y * 2.0:\n        print(2)\n    comptime if y:\n        print(3)\n    comptime assert n, \"n\"\n\ndef main():\n    g[1, 1.5]()\n";
    check_once(converted, "converted_condition.mojo").expect("a converting leaf checks");
}

#[test]
fn a_conforms_to_arm_licenses_its_trait_for_the_arm_alone() {
    // The pin licenses a `conforms_to` proof inside the arm it guards, for a
    // plain parameter, a pack element, and a reflected field type alike.
    let plain = "def show[T: AnyType](x: T):\n    comptime if conforms_to(T, Writable):\n        print(x)\n    else:\n        print(\"?\")\n\ndef main():\n    print(1)\n";
    check_once(plain, "arm_plain.mojo").expect("a plain parameter is licensed");
    let pack = "def show[*Ts: AnyType](*args: *Ts):\n    comptime for i in range(args.__len__()):\n        comptime if conforms_to(Ts[i], Writable):\n            print(args[i])\n\ndef main():\n    print(1)\n";
    check_once(pack, "arm_pack.mojo").expect("a pack element is licensed");
    let field = "def show[T: AnyType]():\n    comptime r = reflect[T]\n    comptime for i in range(r.field_count()):\n        comptime FT = r.field_at[i].T\n        comptime if conforms_to(FT, Defaultable & Writable & Deinitable):\n            print(FT())\n\ndef main():\n    print(1)\n";
    check_once(field, "arm_field.mojo").expect("a field type is licensed");
    // The proof ends with the arm.
    let after = "def show[T: AnyType](x: T):\n    comptime if conforms_to(T, Writable):\n        pass\n    print(x)\n\ndef main():\n    print(1)\n";
    let error = check_once(after, "arm_after.mojo").expect_err("the arm's proof ended");
    assert!(
        error
            .to_string()
            .contains("does not conform to trait 'Writable'"),
        "{error}"
    );
}

#[test]
fn a_reflected_field_proof_is_keyed_by_its_element() {
    // Proving the first field's type licenses nothing of the field at the
    // loop index, which is the one the arm constructs.
    let source = "def defaults[T: AnyType]():\n    comptime r = reflect[T]\n    comptime types = r.field_types()\n    comptime for i in range(r.field_count()):\n        comptime if conforms_to(types[0], Defaultable & Writable):\n            comptime FT = types[i]\n            print(FT())\n\ndef main():\n    print(1)\n";
    let error =
        check_once(source, "proof_positional.mojo").expect_err("the proof names another element");
    assert!(
        error
            .to_string()
            .contains("does not conform to trait 'Defaultable'"),
        "{error}"
    );
}

/// The one check of `source`, as `Compiler::check_source` runs it: every
/// `comptime if` arm and `comptime for` body is checked with the
/// declaration's parameters symbolic.
fn check_once(source: &str, file: &str) -> Result<(), mojito::error::TypeError> {
    checked_source_with_std(source, file).map(|_| ())
}

#[test]
fn a_pack_body_without_a_symbolic_rule_is_rejected() {
    // A pack that is still a parameter is the library's `VariadicPack`, whose
    // members are its declared ones, as at the pin: it declares no
    // `__getitem__` (upstream's bracket accessor is `__getitem_param__`). The
    // one check judges every body with its binders symbolic, so the body is
    // rejected without waiting for an instantiation.
    let source = "def outer[*Ts: Writable](*a: *Ts):\n    print(a.__getitem__[0]())\n\ndef main():\n    outer(1, \"two\")\n";
    let error = check_once(source, "pack_no_verdict.mojo").expect_err("no such member");
    assert!(
        error.to_string().contains("has no field '__getitem__'"),
        "{error}"
    );
}

#[test]
fn a_body_forwarding_its_pack_is_validated_from_its_template() {
    // `inner(*a)` binds `inner`'s pack to `outer`'s whole pack, so `outer`
    // gets a verdict: the untaken arm after the call is reported from the
    // template, and no body is left to its per-instantiation check.
    let source = "def inner[*Ts: Writable](*a: *Ts):\n    comptime for i in range(a.__len__()):\n        print(a[i])\n\ndef outer[*Ts: Writable](*a: *Ts):\n    inner(*a)\n    comptime if 1 > 2:\n        var x: Int = \"bad\"\n\ndef main():\n    outer(1, \"two\")\n";
    let error = check_once(source, "pack_forwarding.mojo")
        .expect_err("the untaken arm of `outer` is invalid");
    assert!(
        error
            .to_string()
            .contains("expected Int, found StringLiteral"),
        "{error}"
    );
}

#[test]
fn overloads_of_one_generic_method_own_distinct_binders() {
    // Two overloads of `pick` whose slots agree are two declarations: each
    // owns its `U` under its own declaration-relative owner.
    let source = "struct Box[T: Copyable & Deinitable](Copyable):\n    var v: Self.T\n\n    def __init__(out self, v: Self.T):\n        self.v = v.copy()\n\n    def pick[U: Copyable & Deinitable](self, u: U, t: Self.T) -> Int:\n        return 1\n\n    def pick[U: Copyable & Deinitable](self, u: U, s: String) -> Int:\n        return 2\n\ndef main():\n    var b = Box[Int](3)\n    print(b.pick[Float64](1.5, 4))\n";
    let checked = checked_source_with_std(source, "overload_binders.mojo").expect("check");
    let (module, methods) = checked
        .statements()
        .iter()
        .find_map(|statement| match &statement.kind {
            mojito::ast::StmtKind::Struct { name, methods, .. } if name == "Box" => {
                Some((statement.module.clone(), methods))
            }
            _ => None,
        })
        .expect("Box");
    let owners: Vec<(String, String)> = methods
        .iter()
        .enumerate()
        .filter(|(_, method)| method.name.starts_with("pick") && !method.type_params.is_empty())
        .map(|(index, method)| {
            let site = mojito::checked::GenericSite::Method {
                module: module.clone(),
                declaration: "Box".to_string(),
                method: index,
            };
            let decls = declared_params(&checked, &site);
            let [
                Declared {
                    decl: DeclExtra::Type { owner, .. },
                    ..
                },
            ] = decls.as_slice()
            else {
                panic!("one type binder: {decls:?}");
            };
            (method.params[1].name.clone(), owner.clone())
        })
        .collect();
    let owner_of = |param: &str| -> Vec<&str> {
        owners
            .iter()
            .filter(|(name, _)| name == param)
            .map(|(_, owner)| owner.as_str())
            .collect()
    };
    let (by_t, by_s) = (owner_of("t"), owner_of("s"));
    assert!(!by_t.is_empty() && !by_s.is_empty(), "{owners:?}");
    assert!(by_t.iter().all(|owner| *owner == by_t[0]), "{owners:?}");
    assert!(by_s.iter().all(|owner| *owner == by_s[0]), "{owners:?}");
    assert_ne!(by_t[0], by_s[0]);
    assert_eq!(
        mojito::symbol::declaration_owner_name(by_s[0]),
        Some("Box.pick"),
        "{owners:?}"
    );
}

/// A residual constraint is neither false nor a proof, and negating it proves
/// nothing either. The pinned Mojo requires evidence at every application
/// (`assets/type_error/param_expr_where_residual.mojo`): canonical identity,
/// a concrete fold, or the enclosing declaration's own `where`.
#[test]
fn param_expr_residual_is_not_false() {
    let check = "def check[n: Int, m: Int]() -> Int where n + 1 == m:\n    return m\n\n";
    let negated = "def check[n: Int, m: Int]() -> Int where not (n + 1 == m):\n    return m\n\n";
    let ordered = "def check[n: Int, m: Int]() -> Int where n < m:\n    return m\n\n";
    let lacking = |error: TypeError| {
        let text = error.to_string();
        assert!(
            text.contains("lacking evidence to prove correctness"),
            "{text}"
        );
    };

    // Proved by canonical identity, with the parameters still symbolic.
    ok_std(&format!(
        "{check}def outer[n: Int]() -> Int:\n    return check[n, 1 + n]()\n"
    ));
    // Unresolved: not accepted as true, and not reported as false.
    lacking(err_std(&format!(
        "{ordered}def outer[n: Int, k: Int]() -> Int:\n    return check[n, k]()\n"
    )));
    // `not` over the same unresolved comparison is unresolved too — the old
    // Bool evaluator turned the missing proof into an acceptance here.
    lacking(err_std(&format!(
        "{negated}def outer[n: Int, k: Int]() -> Int:\n    return check[n, k]()\n"
    )));
    // The enclosing declaration's own clause is the evidence, in either
    // operand order.
    ok_std(&format!(
        "{ordered}def outer[n: Int, k: Int]() -> Int where n < k:\n    return check[n, k]()\n"
    ));
    ok_std(&format!(
        "{check}def outer[n: Int, k: Int]() -> Int where k == n + 1:\n    return check[n, k]()\n"
    ));
    // A method's own clause is evidence inside its body, over `Self.n` too.
    ok_std(&format!(
        "{ordered}struct Box[n: Int](Copyable, Movable):\n    var v: Int\n\n    \
         def __init__(out self):\n        self.v = Self.n\n\n    \
         def above[k: Int](self) -> Int where Self.n < k:\n        return check[Self.n, k]()\n"
    ));
    lacking(err_std(&format!(
        "{ordered}struct Box[n: Int](Copyable, Movable):\n    var v: Int\n\n    \
         def __init__(out self):\n        self.v = Self.n\n\n    \
         def above[k: Int](self) -> Int:\n        return check[Self.n, k]()\n"
    )));
    // An assumption about other parameters is not evidence.
    lacking(err_std(&format!(
        "{ordered}def outer[n: Int, k: Int, j: Int]() -> Int where n < j:\n    return check[n, k]()\n"
    )));
    // Concrete applications fold to a definite verdict.
    ok_std(&format!("{check}def main():\n    print(check[3, 4]())\n"));
    let violated = err_std(&format!("{check}def main():\n    print(check[3, 5]())\n")).to_string();
    assert!(violated.contains("violated constraint"), "{violated}");
    ok_std(&format!("{negated}def main():\n    print(check[3, 5]())\n"));
    let violated =
        err_std(&format!("{negated}def main():\n    print(check[3, 4]())\n")).to_string();
    assert!(violated.contains("violated constraint"), "{violated}");
}

/// Equal parameter expressions are one type before any value is supplied;
/// unproved ones are not, and same-spelled parameters of unrelated
/// declarations do not alias.
#[test]
fn param_expr_types_compare_by_canonical_form() {
    let buf = "struct Buf[n: Int](Copyable, Movable):\n    var value: Int\n\n    def __init__(out self, value: Int):\n        self.value = value\n\n";
    ok_std(&format!(
        "{buf}def reorder[n: Int](var x: Buf[n + 1]) -> Buf[1 + n]:\n    return x^\n\n\
         def distribute[n: Int](var x: Buf[(n + 1) * 4]) -> Buf[n * 4 + 4]:\n    return x^\n\n\
         def collect[n: Int](var x: Buf[n + n]) -> Buf[2 * n]:\n    return x^\n"
    ));
    let mismatch = err_std(&format!(
        "{buf}def wrong[n: Int](var x: Buf[n + 1]) -> Buf[n + 2]:\n    return x^\n"
    ))
    .to_string();
    assert!(
        mismatch.contains("Buf[n + 2]") && mismatch.contains("Buf[n + 1]"),
        "{mismatch}"
    );
    // Unary negation is an opaque atom, as at the pin.
    err_std(&format!(
        "{buf}def negated[n: Int](var x: Buf[-(-n)]) -> Buf[n]:\n    return x^\n"
    ));
    // `n` of `inner` and `n` of `outer` are different parameters: the call
    // binds one to the other rather than the spellings coinciding.
    ok_std(&format!(
        "{buf}def inner[n: Int](var x: Buf[n + 1]) -> Buf[n + 1]:\n    return x^\n\n\
         def outer[n: Int](var x: Buf[n + 2]) -> Buf[n + 2]:\n    return inner[n + 1](x^)\n"
    ));
}

#[test]
fn augmented_assignment_dispatches_through_a_bounds_inplace_dunder() {
    // `a += b` on a bare `T` selects `__iadd__` through a bound that
    // requires it, as the call `a.__iadd__(b)` does; a bound requiring none
    // keeps the builtin operator, which a bare `T` does not have.
    let accum = "trait Accum:\n    def __iadd__(mut self, rhs: Self):\n        ...\n\n";
    ok_std(&format!(
        "{accum}def add_in[T: Accum & ImplicitlyCopyable](mut a: T, b: T):\n    a += b\n"
    ));
    let mismatched = err_std(&format!(
        "{accum}def add_in[T: Accum & ImplicitlyCopyable](mut a: T):\n    a += 1\n"
    ));
    assert!(
        mismatched.to_string().contains("__iadd__"),
        "unexpected error: {mismatched}"
    );
    let unbound =
        err_std("def add_in[T: ImplicitlyCopyable & Writable](mut a: T, b: T):\n    a += b\n");
    assert!(
        matches!(unbound, TypeError::BadOperator { .. }),
        "unexpected error: {unbound}"
    );
}

#[test]
fn mlir_op_outside_the_bundled_library_is_rejected() {
    // The pin accepts `__mlir_op` in user code; Mojito admits
    // `lit.ownership.mark_initialized` and `lit.ownership.mark_destroyed`
    // only in the bundled modules that reach compiler-private storage, so a
    // user initializer's spelling is a subset rejection, not a divergence
    // fixture.
    let error = err(
        "struct Box(Movable):\n    var a: Int\n\n    def __init__(out self):\n        __mlir_op.`lit.ownership.mark_initialized`(__get_mvalue_as_litref(self.a))\n        Pointer(to=self.a).unsafe_write(1)\n\ndef main():\n    var x = Box()\n    print(x.a)\n",
    );
    assert!(
        error.to_string().contains(
            "'__mlir_op' is accepted only as 'lit.ownership.mark_initialized' or \
             'lit.ownership.mark_destroyed' over '__get_mvalue_as_litref(place)' in the \
             bundled standard library"
        ),
        "{error}"
    );
}

#[test]
fn kgen_source_loc_types_its_location_tuple() {
    // Upstream's `source_location` and `call_location` spell
    // `kgen.source_loc` with a compile-time `inlineCount` and the
    // `(index, index, !kgen.string)` tuple as its `_type`; any other result
    // type is rejected.
    ok_std(
        "def main():\n    var line, col, file_name = __mlir_op.`kgen.source_loc`[inlineCount=Int(0).__mlir_index__(), _type=Tuple[__mlir_type.index, __mlir_type.index, __mlir_type.`!kgen.string`]]()\n    print(Int(SIMDLength(mlir_value=line)))\n",
    );
    let error = err_std(
        "def main():\n    var t = __mlir_op.`kgen.source_loc`[inlineCount=Int(0).__mlir_index__(), _type=Tuple[Int, Int]]()\n",
    );
    assert!(
        error
            .to_string()
            .contains("result type must be 'Tuple[index, index, !kgen.string]'"),
        "{error}"
    );
}

#[test]
fn reference_pack_type_and_extract_resolve() {
    // Upstream's `VariadicPack._mlir_type` spelling is a reference pack over
    // the struct's type pack and origin, and `lit.ref.pack.extract` reads an
    // element reference out of it; the bundled `VariadicPack` can be named,
    // its length and elements read.
    ok_std(
        "struct P[mut: Bool, //, o: Origin[mut=mut], *Ts: Writable]:\n    var v: __mlir_type[`!lit.ref.pack<:param_list<`, Writable, `> `, Self.Ts.values, `, `, Self.o._mlir_origin, `>`]\n\n    def first(self) -> ref[Self.o] Self.Ts[0]:\n        var r = __mlir_op.`lit.ref.pack.extract`[index=Int(0).__mlir_index__()](self.v)\n        return Pointer(_mlir_value=r)[]\n\ndef count[*Ts: Writable](p: VariadicPack[element_trait=Writable, False, *Ts]) -> Int:\n    return len(p)\n\ndef first[*Ts: Writable](p: VariadicPack[element_trait=Writable, False, *Ts]) -> String:\n    return String(p[0])\n\ndef main():\n    print(1)\n",
    );
}

#[test]
fn reference_pack_extract_rejects_other_operands() {
    let error = err_std(
        "struct P[*Ts: Writable]:\n    var v: __mlir_type[`!kgen.struct<`, ~Self.Ts.values, `>`]\n\n    def first(self) -> Int:\n        var r = __mlir_op.`lit.ref.pack.extract`[index=Int(0).__mlir_index__()](self.v)\n        return 0\n\ndef main():\n    print(1)\n",
    );
    assert!(
        error
            .to_string()
            .contains("operand #0 must be a '!lit.ref.pack'"),
        "{error}"
    );
    let error = err_std(
        "struct P[*Ts: Writable]:\n    var v: __mlir_type[`!lit.ref.pack<:param_list<`, Writable, `> `, Self.Ts.values, `, `, Int, `>`]\n\ndef main():\n    print(1)\n",
    );
    assert!(error.to_string().contains("MLIR type"), "{error}");
}

#[test]
fn lit_ref_type_reads_an_origin_operand() {
    // Upstream's `!lit.ref<T, origin._mlir_origin[, 0]>` names a reference
    // to `T` under a struct's or a function's origin binder.
    ok_std(
        "struct V[T: AnyType, o: ImmOrigin]:\n    comptime R = __mlir_type[`!lit.ref<`, Self.T, `, `, Self.o._mlir_origin, `, `, `0`, `>`]\n    comptime G = __mlir_type[`!lit.ref<`, Self.T, `, `, Self.o._mlir_origin, `>`]\n\ndef f[o: ImmOrigin](p: Pointer[Int, o]) -> Int:\n    comptime R = V[Int, o].R\n    return p[]\n\ndef main():\n    var x = 1\n    comptime R = V[Int, origin_of(x)].G\n    print(f(Pointer(to=x)))\n",
    );
}

#[test]
fn litref_place_is_writable_as_its_origin_is() {
    // `__get_litref_as_mvalue(r)` is the place the `!lit.ref` `r` refers
    // to, stored through as `r`'s origin allows: a `mut` parameter's place
    // takes a store and an augmented store, a read one's rejects them.
    ok_std(concat!(
        "def f(mut x: Int):\n",
        "    __get_litref_as_mvalue(__get_mvalue_as_litref(x)) = 2\n",
        "    __get_litref_as_mvalue(__get_mvalue_as_litref(x)) += 3\n",
        "def main():\n",
        "    var y = 1\n",
        "    f(y)\n",
        "    print(y)\n",
    ));
    let error = check_with_std(concat!(
        "def f(x: Int):\n",
        "    __get_litref_as_mvalue(__get_mvalue_as_litref(x)) = 2\n",
        "def main():\n",
        "    f(1)\n",
        "    print(1)\n",
    ))
    .expect_err("a store through an immutable `!lit.ref` is rejected");
    assert!(
        error
            .to_string()
            .contains("immutable reference returned by call '__get_litref_as_mvalue()'"),
        "{error}"
    );
}

#[test]
fn raw_pointer_types_take_an_address_space() {
    // Upstream's `!lit.ref<T, origin, as>` and `!kgen.pointer<T, as>` name
    // their address space as a literal index or as an `AddressSpace`'s
    // `_value._mlir_value`, as `Pointer._mlir_lit_ref` and
    // `Pointer._mlir_type` spell it.
    ok_std(concat!(
        "struct V[T: AnyType, o: ImmOrigin, a: AddressSpace]:\n",
        "    comptime R = __mlir_type[`!lit.ref<`, Self.T, `, `, Self.o._mlir_origin, `, `, `1`, `>`]\n",
        "    comptime S = __mlir_type[`!lit.ref<`, Self.T, `, `, Self.o._mlir_origin, `, `, Self.a._value._mlir_value, `>`]\n",
        "    comptime K = __mlir_type[`!kgen.pointer<`, Self.T, `, `, Self.a._value._mlir_value, `>`]\n",
        "    comptime L = __mlir_type[`!kgen.pointer<`, Self.T, `, `, `3`, `>`]\n",
        "def main():\n",
        "    var x = 1\n",
        "    comptime R = V[Int, origin_of(x), AddressSpace.shared].R\n",
        "    comptime K = V[Int, origin_of(x), AddressSpace.shared].K\n",
        "    print(x)\n",
    ));
}

#[test]
fn a_pointer_mlir_value_field_store_needs_a_mutable_place() {
    // A pointer's one field, `_mlir_value`, stores the whole pointer, as
    // upstream's `Pointer.__init__` writes it, through a mutable place only.
    ok_std(concat!(
        "def main():\n",
        "    var x = 5\n",
        "    var p = Pointer(to=x).unsafe_origin_cast[MutAnyOrigin]()\n",
        "    var q = Pointer(to=x).unsafe_origin_cast[MutAnyOrigin]()\n",
        "    p._mlir_value = q._mlir_value\n",
        "    print(p[])\n",
    ));
    let error = err_std(concat!(
        "def f(p: Pointer[Int, MutAnyOrigin], q: Pointer[Int, MutAnyOrigin]):\n",
        "    p._mlir_value = q._mlir_value\n",
        "def main():\n",
        "    print(1)\n",
    ));
    assert!(
        matches!(error, TypeError::ImmutableBinding(ref name) if name == "p"),
        "unexpected error: {error:?}"
    );
}

#[test]
fn pointer_address_space_must_be_an_address_space() {
    // The slot takes an `AddressSpace`, never an `Int` or an origin; an
    // `address_space=_` hole is not concrete where nothing solves it (an
    // uninitialized local, a field, a result); and a pointer in another
    // space does not convert to a generic one.
    for (source, message) in [
        (
            "def f(p: Pointer[Int, _, address_space=3]) -> Int:\n    return p[]\n\ndef main():\n    print(1)\n",
            "expected AddressSpace",
        ),
        (
            "def main():\n    var x = 1\n    var p: Pointer[Int, origin_of(x), address_space=_]\n    p = Pointer(to=x)\n    print(p[])\n",
            "is not concrete, use '[]'",
        ),
        (
            "struct S:\n    var p: Pointer[Int, MutAnyOrigin, address_space=_]\n\ndef main():\n    print(1)\n",
            "is not concrete, use '[]'",
        ),
        (
            "def f(p: Pointer[Int, MutAnyOrigin]) -> Pointer[Int, MutAnyOrigin, address_space=_]:\n    return p\n\ndef main():\n    print(1)\n",
            "is not concrete, use '[]'",
        ),
        (
            "struct V[T: AnyType, o: ImmOrigin]:\n    comptime R = __mlir_type[`!lit.ref<`, Self.T, `, `, Self.o._mlir_origin, `, `, Self.o._mlir_origin, `>`]\n\ndef main():\n    var x = 1\n    comptime R = V[Int, origin_of(x)].R\n    print(x)\n",
            "index",
        ),
        (
            "def main():\n    var x = 5\n    var y: Pointer[Int, origin_of(x)] = Pointer(to=x).unsafe_address_space_cast[AddressSpace.local]()\n    print(y[])\n",
            "address_space=AddressSpace.local",
        ),
    ] {
        let error = err_std(source);
        assert!(error.to_string().contains(message), "{error}");
    }
    // A parameter's hole is an infer-only binder each call solves, and an
    // initialized local's takes its initializer's space.
    ok_std(
        "def f(p: Pointer[Int, _, address_space=_]) -> Int:\n    return p[]\n\ndef main():\n    var x = 1\n    var p: Pointer[Int, origin_of(x), address_space=_] = Pointer(to=x)\n    print(f(p))\n",
    );
}

#[test]
fn pop_and_index_ops_type_as_their_verifiers_do() {
    // `pop` arithmetic keeps its operands' `!kgen.simd` storage type, which
    // `mlir_value=` takes back, `pop.cmp` gives the mask's, `pop.cast` (to and from `bool` lanes too) and
    // `pop.simd.splat` the `_type` they name, `pop.max` takes `bool` lanes,
    // and an `index` op takes and gives `__mlir_type.index` values, a
    // signed or unsigned compare an `i1`.
    ok_std(
        "def main():\n    var a = SIMD[DType.int32, 4](1, 2, 3, 4)\n    var s = SIMD[DType.int32, 4](mlir_value=__mlir_op.`pop.add`(a._mlir_value, a._mlir_value))\n    var m = SIMD[DType.bool, 4](mlir_value=__mlir_op.`pop.cmp`[pred=__mlir_attr.`#kgen.cmp_pred<lt>`](a._mlir_value, s._mlir_value))\n    var f = SIMD[DType.float32, 4](mlir_value=__mlir_op.`pop.cast`[_type=SIMD[DType.float32, 4]._mlir_type, fastmathFlags=__mlir_attr.`#pop.fmf<fast>`](a._mlir_value))\n    var t = SIMD[DType.float32, 4](mlir_value=__mlir_op.`pop.simd.splat`[_type=SIMD[DType.float32, 4]._mlir_type](Float32(2.5)._mlir_value))\n    var c = SIMD[DType.bool, 4](mlir_value=__mlir_op.`pop.cast`[_type=SIMD[DType.bool, 4]._mlir_type](a._mlir_value))\n    var w = SIMD[DType.float32, 4](mlir_value=__mlir_op.`pop.cast`[_type=SIMD[DType.float32, 4]._mlir_type](c._mlir_value))\n    var h = SIMD[DType.bool, 4](mlir_value=__mlir_op.`pop.max`(m._mlir_value, c._mlir_value))\n    var x = Int(3).__mlir_index__()\n    var y = __mlir_op.`index.add`(x, x)\n    var b: Bool = __mlir_op.`index.cmp`[pred=__mlir_attr.`#index.cmp_predicate<slt>`](x, y)\n    var u: Bool = __mlir_op.`index.cmp`[pred=__mlir_attr.`#index.cmp_predicate<ult>`](x, y)\n    print(s, m, f, t, c, w, h, Int(mlir_value=y), Bool(value=b), Bool(value=u))\n",
    );
}

#[test]
fn pop_and_index_ops_outside_the_subset_are_rejected() {
    // Mojito rejects an op outside the admitted set, and a bitwise op over
    // float lanes, which the pin's verifier admits and its LLVM translation
    // rejects unless it folds (`x & x`).
    for (source, message) in [
        (
            "def main():\n    var a = SIMD[DType.int32, 2](1, 2)\n    print(SIMD[DType.int32, 2](mlir_value=__mlir_op.`pop.int_literal_convert`(a._mlir_value, a._mlir_value)))\n",
            "'__mlir_op.`pop.int_literal_convert`' is outside the subset",
        ),
        (
            "def main():\n    var a = SIMD[DType.float32, 2](1, 2)\n    var b = SIMD[DType.float32, 2](3, 4)\n    print(SIMD[DType.float32, 2](mlir_value=__mlir_op.`pop.simd.and`(a._mlir_value, b._mlir_value)))\n",
            "'pop.simd.and' over float lanes is outside the subset",
        ),
    ] {
        let error = err_std(source);
        assert!(error.to_string().contains(message), "{error}");
    }
}

#[test]
fn pop_and_index_op_verifier_errors_are_rejected() {
    // The pin's verifier rejects each of these.
    for (source, message) in [
        (
            "def main():\n    var a = SIMD[DType.bool, 2](True, False)\n    print(SIMD[DType.bool, 2](mlir_value=__mlir_op.`pop.add`(a._mlir_value, a._mlir_value)))\n",
            "element type is integer or float dtype",
        ),
        (
            "def main():\n    var a = SIMD[DType.float32, 2](1, 2)\n    print(SIMD[DType.float32, 2](mlir_value=__mlir_op.`pop.shl`(a._mlir_value, a._mlir_value)))\n",
            "element type is integral dtype",
        ),
        (
            "def main():\n    var y = Int32(3)\n    print(Int(mlir_value=__mlir_op.`index.add`(y._mlir_value, y._mlir_value)))\n",
            "op operand #0 must be index",
        ),
        (
            "def main():\n    var a = SIMD[DType.int32, 2](1, 2)\n    print(SIMD[DType.int32, 2](mlir_value=__mlir_op.`pop.add`[pred=__mlir_attr.`#kgen.cmp_pred<lt>`](a._mlir_value, a._mlir_value)))\n",
            "attribute 'pred' is not an inherent attribute of 'pop.add'",
        ),
        (
            "def main():\n    var a = SIMD[DType.int32, 2](1, 2)\n    print(SIMD[DType.int32, 2](mlir_value=__mlir_op.`pop.add`[fastmathFlags=__mlir_attr.`#pop.fmf<bogus>`](a._mlir_value, a._mlir_value)))\n",
            "failed to parse POP_FastmathFlagsAttr parameter 'value'",
        ),
        (
            "def main():\n    var a = SIMD[DType.int32, 2](1, 2)\n    print(SIMD[DType.int32, 2](mlir_value=__mlir_op.`pop.max`[fastmathFlags=__mlir_attr.`#pop.fmf<fast>`](a._mlir_value, a._mlir_value)))\n",
            "attribute 'fastmathFlags' is not an inherent attribute of 'pop.max'",
        ),
        (
            "def main():\n    var a = SIMD[DType.int32, 2](1, 2)\n    print(SIMD[DType.int32, 2](mlir_value=__mlir_op.`pop.simd.shuffle`[_type=SIMD[DType.int32, 2]._mlir_type](a._mlir_value, a._mlir_value)))\n",
            "op requires attribute 'mask'",
        ),
        (
            "def main():\n    var a = SIMD[DType.float32, 2](1, 2)\n    print(SIMD[DType.float32, 4](mlir_value=__mlir_op.`pop.cast`[_type=SIMD[DType.float32, 4]._mlir_type](a._mlir_value)))\n",
            "are cast incompatible",
        ),
    ] {
        let error = err_std(source);
        assert!(error.to_string().contains(message), "{error}");
    }
}

#[test]
fn bracketed_mlir_attr_outside_the_subset_is_rejected() {
    // A bracketed attribute with operands is read only as
    // `#kgen.param_list.size` or `#kgen.param_list.get`; any other is an
    // explicit rejection, never an unknown type.
    let error = check_with_std(
        "def main():\n    comptime r = __mlir_attr[`#kgen.param_list.reduce<`, 3, `> : index`]\n    print(Int(mlir_value=r))\n",
    )
    .expect_err("expected a type error");
    assert!(
        error
            .to_string()
            .contains("'__mlir_attr[`#kgen.param_list.reduce<{}> : index`]' is outside the subset"),
        "{error}"
    );
}

#[test]
fn kgen_pointer_maps_and_load_indirect_type_as_upstream() {
    // `variadic_ptr_map` and `variadic_ptrremove_map` read a list of types,
    // a `!kgen.struct<:param_list<type> L>` is the literal
    // struct of the list, and `kgen.struct.load_indirect` loads a struct of
    // pointers into the struct of their pointees, as the bundled
    // `VariadicPack.get_loaded_kgen_pack` spells them.
    ok_std(concat!(
        "from std.builtin.variadics import _MLIR\n",
        "struct P[*Ts: AnyType]:\n",
        "    comptime _kgen_element_types = rebind[\n",
        "        _MLIR.KGENParamListType[__mlir_type.`!kgen.type`]\n",
        "    ](Self.Ts.values)\n",
        "    comptime _pointers = __mlir_attr[\n",
        "        `#kgen.param.expr<variadic_ptr_map, `, Self._kgen_element_types,\n",
        "        `, 0: index>: `, _MLIR.KGENParamListType[__mlir_type.`!kgen.type`],\n",
        "    ]\n",
        "    comptime _pointer_struct = __mlir_type[\n",
        "        `!kgen.struct<:param_list<type> `, Self._pointers, `>`,\n",
        "    ]\n",
        "    comptime _removed = __mlir_attr[\n",
        "        `#kgen.param.expr<variadic_ptrremove_map, `, Self._pointers,\n",
        "        `>: `, _MLIR.KGENParamListType[__mlir_type.`!kgen.type`],\n",
        "    ]\n",
        "def popcount[*Ts: AnyType](*args: *Ts) -> Int32:\n",
        "    var loaded = __mlir_op.`kgen.struct.load_indirect`(args.get_as_kgen_pack())\n",
        "    return __mlir_op.`pop.call_llvm_intrinsic`[\n",
        "        intrin=\"llvm.ctpop\".value, _type=Int32, hasSideEffects=False.__mlir_i1__()\n",
        "    ](loaded)\n",
        "def main():\n",
        "    print(popcount(Int32(7)))\n",
    ));
    // The map takes any address space, each pointer carrying it.
    ok_std(concat!(
        "from std.builtin.variadics import _MLIR\n",
        "struct P[*Ts: AnyType]:\n",
        "    comptime _pointers = __mlir_attr[\n",
        "        `#kgen.param.expr<variadic_ptr_map, `, rebind[\n",
        "            _MLIR.KGENParamListType[__mlir_type.`!kgen.type`]\n",
        "        ](Self.Ts.values),\n",
        "        `, 1: index>: `, _MLIR.KGENParamListType[__mlir_type.`!kgen.type`],\n",
        "    ]\n",
        "    comptime _removed = __mlir_attr[\n",
        "        `#kgen.param.expr<variadic_ptrremove_map, `, Self._pointers,\n",
        "        `>: `, _MLIR.KGENParamListType[__mlir_type.`!kgen.type`],\n",
        "    ]\n",
        "def main():\n    print(1)\n",
    ));
    {
        let (source, message) = (
            "def main():\n    var x = 1\n    var y = __mlir_op.`kgen.struct.load_indirect`(x)\n",
            "op operand must be a '!kgen.struct' of '!kgen.pointer's",
        );
        let error = err_std(source);
        assert!(error.to_string().contains(message), "{error}");
    }
}

#[test]
fn mlir_i1_is_no_condition_and_bool_storage_is_an_ordinary_field() {
    // An `i1` declares no `__bool__`, so it is no condition, as at the pin.
    let error =
        err_std("def main():\n    var a = True.__mlir_i1__()\n    if a:\n        print(1)\n");
    assert!(
        error
            .to_string()
            .contains("'__mlir_type.i1' does not implement the '__bool__' method"),
        "{error}"
    );
    // A `Bool`'s `_mlir_value` is an ordinary field of the declared struct,
    // so a store outside its initializers checks, as at the pin.
    ok_std("def main():\n    var t = True\n    t._mlir_value = False._mlir_value\n    print(t)\n");
}

#[test]
fn pop_simd_lane_ops_type_as_their_verifiers_do() {
    // `select` keeps its cases' type, `extractelement` and the reductions
    // give one lane (`!kgen.scalar<dt>`), which `Bool(mlir_value=)` takes
    // for `bool` lanes, and `insertelement` keeps the vector's type.
    ok_std(
        "def main():\n    var a = SIMD[DType.int32, 4](1, 2, 3, 4)\n    var m = a.gt(2)\n    var s = SIMD[DType.int32, 4](mlir_value=__mlir_op.`pop.simd.select`(m._mlir_value, a._mlir_value, a._mlir_value))\n    var e = Int32(mlir_value=__mlir_op.`pop.simd.extractelement`(a._mlir_value, Int(1)._mlir_value))\n    var w = SIMD[DType.int32, 4](mlir_value=__mlir_op.`pop.simd.insertelement`(a._mlir_value, e._mlir_value, Int(0)._mlir_value))\n    var all = Bool(mlir_value=__mlir_op.`pop.simd.reduce_and`(m._mlir_value))\n    var bits = Int32(mlir_value=__mlir_op.`pop.simd.reduce_or`(a._mlir_value))\n    print(s, e, w, all, bits)\n",
    );
    for (source, message) in [
        (
            "def main():\n    var a = SIMD[DType.int32, 2](1, 2)\n    print(SIMD[DType.int32, 2](mlir_value=__mlir_op.`pop.simd.select`(a._mlir_value, a._mlir_value, a._mlir_value)))\n",
            "op operand #0 must be !kgen.simd<N, bool>",
        ),
        (
            "def main():\n    var a = SIMD[DType.int32, 2](1, 2)\n    var b = SIMD[DType.int64, 2](1, 2)\n    var m = a.gt(1)\n    print(SIMD[DType.int32, 2](mlir_value=__mlir_op.`pop.simd.select`(m._mlir_value, a._mlir_value, b._mlir_value)))\n",
            "have same type",
        ),
        (
            "def main():\n    var a = SIMD[DType.int32, 2](1, 2)\n    print(Int32(mlir_value=__mlir_op.`pop.simd.extractelement`(a._mlir_value, Int32(1)._mlir_value)))\n",
            "op operand #1 must be !kgen.scalar<index>, but got '!kgen.scalar<si32>'",
        ),
        (
            "def main():\n    var a = SIMD[DType.int32, 2](1, 2)\n    print(Int32(mlir_value=__mlir_op.`pop.simd.extractelement`(a._mlir_value, Int(1).__mlir_index__())))\n",
            "op operand #1 must be !kgen.scalar<index>, but got 'index'",
        ),
        (
            "def main():\n    var a = SIMD[DType.int32, 2](1, 2)\n    print(SIMD[DType.int32, 2](mlir_value=__mlir_op.`pop.simd.insertelement`(a._mlir_value, Int64(9)._mlir_value, Int(1)._mlir_value)))\n",
            "value type matches dtype of the vector operand",
        ),
        (
            "def main():\n    var a = SIMD[DType.float32, 2](1, 2)\n    print(Float32(mlir_value=__mlir_op.`pop.simd.reduce_and`(a._mlir_value)))\n",
            "element type is integral or bool dtype",
        ),
        (
            "def main():\n    var a = SIMD[DType.int32, 2](1, 2)\n    print(Bool(mlir_value=__mlir_op.`pop.simd.reduce_and`(a._mlir_value)))\n",
            "invalid call to 'Bool': no constructor overload matches",
        ),
    ] {
        let error = err_std(source);
        assert!(error.to_string().contains(message), "{error}");
    }
}

#[test]
fn pop_select_types_as_its_verifier_does() {
    // A `Bool`'s `!kgen.scalar<bool>` storage selects one of two cases of
    // one trivially register-passable type, which the result has; the
    // struct case is `assets/ok/mlir_pop_select.mojo`.
    ok_std(
        "def main():\n    var c = 3 > 2\n    var n: Int = __mlir_op.`pop.select`(c.__mlir_bool__(), Int(1), Int(2))\n    var v: SIMD[DType.int8, 4] = __mlir_op.`pop.select`(c.__mlir_bool__(), SIMD[DType.int8, 4](1), SIMD[DType.int8, 4](2))\n    var b: Bool = __mlir_op.`pop.select`(c.__mlir_bool__(), False, True)\n    print(n, v, b)\n",
    );
    for (source, message) in [
        (
            "def main():\n    var c = 3 > 2\n    print(__mlir_op.`pop.select`(c, Int(1), Int(2)))\n",
            "op operand #0 must be !kgen.scalar<bool>",
        ),
        (
            "def main():\n    var c = 3 > 2\n    print(__mlir_op.`pop.select`(c.__mlir_bool__(), Int(1), UInt8(2)))\n",
            "have same type",
        ),
        (
            "def main():\n    var c = 3 > 2\n    print(__mlir_op.`pop.select`(c.__mlir_bool__(), 1, 2))\n",
            "have same type",
        ),
        (
            "def main():\n    var c = 3 > 2\n    print(__mlir_op.`pop.select`(c.__mlir_bool__(), String(\"a\"), String(\"b\")))\n",
            "Mojito selects trivially register-passable values",
        ),
    ] {
        let error = err_std(source);
        assert!(error.to_string().contains(message), "{error}");
    }
}

#[test]
fn pop_array_ops_take_register_passable_elements() {
    // The ops load an element into a register: a non-register-passable
    // `String` is the pin's rejection, and a register-passable element
    // whose copy or destruction runs code is admitted, since the pin's ops
    // copy its bits and never destroy one.
    ok(
        "def main():\n    var a = __mlir_op.`pop.array.repeat`[_type=__mlir_type[`!pop.array<2, `, Bool, `>`]](True)\n    print(__mlir_op.`pop.array.get`[_type=Bool, index=(1).__mlir_index__()](a))\n",
    );
    ok_std(
        "struct R(RegisterPassable, ImplicitlyCopyable):\n    var x: Int\n    def __init__(out self, x: Int):\n        self.x = x\n    def __init__(out self, *, copy: Self):\n        self.x = copy.x\n    def __del__(deinit self):\n        print(\"del\", self.x)\n\ndef main():\n    var a = __mlir_op.`pop.array.repeat`[_type=__mlir_type[`!pop.array<2, `, R, `>`]](R(7))\n    print(__mlir_op.`pop.array.get`[_type=R, index=(1).__mlir_index__()](a).x)\n",
    );
    let error = err_std(
        "def main():\n    var a = __mlir_op.`pop.array.repeat`[_type=__mlir_type[`!pop.array<2, `, String, `>`]](String(\"hi\"))\n    print(__mlir_op.`pop.array.get`[_type=String, index=(1).__mlir_index__()](a))\n",
    );
    assert!(
        error
            .to_string()
            .contains("cannot load non-register passable type into SSA register"),
        "{error}"
    );
}

#[test]
fn pop_array_holds_every_lifecycle_trait_whatever_its_element() {
    // An MLIR array is bit-copied and never destroys its elements, so a
    // struct holding `!pop.array<1, T>` meets a conformance its own `where`
    // clause gates, as upstream's `MaybeUninit` does; the pin copies an
    // `!pop.array<1, String>` field too.
    ok_std(
        "from std.traits import IsTriviallyCopyable, IsTriviallyMovable\n\nstruct Cell[T: AnyType](\n    ImplicitlyCopyable where (IsTriviallyCopyable[T] and IsTriviallyMovable[T], \"bits\"),\n):\n    var _array: __mlir_type[`!pop.array<1, `, Self.T, `>`]\n\nstruct Holder(ImplicitlyCopyable):\n    var _array: __mlir_type[`!pop.array<1, `, String, `>`]\n\ndef main():\n    pass\n",
    );
}

#[test]
fn pop_call_llvm_intrinsic_types_as_its_verifier_does() {
    // `intrin` is a `!kgen.string`, `_type` names the result, and
    // `hasSideEffects` is a `Bool`'s `__mlir_i1__()`; plain operands pass.
    ok_std(
        "def main():\n    var x = Int32(7)\n    var y: Int32 = __mlir_op.`pop.call_llvm_intrinsic`[intrin=\"llvm.ctlz\".value, _type=Int32, hasSideEffects=False.__mlir_i1__()](x, False.__mlir_i1__())\n    print(y)\n",
    );
    // A symbolic `StringLiteral` binder's `value` is the name an instance
    // closes.
    ok_std(
        "def f[s: StringLiteral, T: Copyable & Deinitable](x: T) -> T:\n    return __mlir_op.`pop.call_llvm_intrinsic`[intrin=s.value, _type=T, hasSideEffects=False.__mlir_i1__()](x)\n\ndef main():\n    print(f[\"llvm.ctpop\"](Int32(7)))\n",
    );
    for (source, message) in [
        (
            "def main():\n    var x = Int32(7)\n    print(__mlir_op.`pop.call_llvm_intrinsic`[intrin=\"llvm.ctpop\".value, hasSideEffects=False.__mlir_i1__()](x))\n",
            "unable to infer result type",
        ),
        (
            "def main():\n    var x = Int32(7)\n    print(__mlir_op.`pop.call_llvm_intrinsic`[intrin=\"llvm.x86.sse.stmxcsr\".value, _type=Int32, hasSideEffects=False.__mlir_i1__()](x))\n",
            "the LLVM intrinsic 'llvm.x86.sse.stmxcsr' is outside the subset",
        ),
        (
            "def main():\n    var x = Int32(7)\n    print(__mlir_op.`pop.call_llvm_intrinsic`[intrin=\"llvm.ctpop\".value, _type=Int64, hasSideEffects=False.__mlir_i1__()](x))\n",
            "the intrinsic signature of 'llvm.ctpop' does not match",
        ),
        (
            "def main():\n    var x = Int32(7)\n    print(__mlir_op.`pop.call_llvm_intrinsic`[intrin=\"llvm.ctpop\".value, _type=Int32, hasSideEffects=False](x))\n",
            "attribute 'hasSideEffects' takes",
        ),
        (
            "def main():\n    print(Int(1).__mlir_i1__())\n",
            "__mlir_i1__",
        ),
    ] {
        let error = err_std(source);
        assert!(error.to_string().contains(message), "{error}");
    }
}

#[test]
fn llvm_intr_trap_is_a_zero_operand_statement() {
    // The LLVM dialect's `llvm.intr.trap` takes nothing and gives nothing,
    // so a `-> Never` body follows it with a loop, as `_abort_base` does.
    ok_std(
        "def die() -> Never:\n    __mlir_op.`llvm.intr.trap`()\n    while True:\n        pass\n\n\ndef main():\n    die()\n",
    );
    let error = err_std("def main():\n    __mlir_op.`llvm.intr.trap`(Int(1).__mlir_index__())\n");
    assert!(
        error.to_string().contains("op requires zero operands"),
        "{error}"
    );
}

#[test]
fn lit_mojo_version_ops_are_zero_operand_index_constants() {
    // `lit.mojo.version.major`/`minor`/`patch` fold to the pin's version
    // components as `index` values, which `MojoVersion` wraps in `Int`.
    ok_std(
        "def main():\n    comptime major = Int(mlir_value=__mlir_op.`lit.mojo.version.major`())\n    print(major)\n",
    );
    let error = err_std(
        "def main():\n    _ = __mlir_op.`lit.mojo.version.minor`(Int(1).__mlir_index__())\n",
    );
    assert!(
        error.to_string().contains("op requires zero operands"),
        "{error}"
    );
}

#[test]
fn alias_construction_needs_arguments_that_bind_its_open_slot() {
    // `Al[origin=O]()` is `Pointer[_, O]()`: no constructor binds `T` from
    // no arguments, the pin's "no matching function in initialization".
    let error = err_std(
        "comptime Al[T: AnyType, origin: ImmOrigin] = Pointer[T, origin]\n\n\ndef main():\n    var q = Al[origin=ImmStaticOrigin]()\n",
    );
    assert!(
        error
            .to_string()
            .contains("no constructor overload matches"),
        "{error}"
    );
}

#[test]
fn global_constant_op_takes_no_operands() {
    // The pin's `pop.global_constant` "requires zero operands": its value
    // is the `value` attribute, never an operand.
    let error = err_std(
        "def main():\n    comptime v = 3\n    _ = __mlir_op.`pop.global_constant`[value=v](Int(1).__mlir_index__())\n",
    );
    assert!(
        error.to_string().contains("op requires zero operands"),
        "{error}"
    );
    let error = err_std("def main():\n    _ = __mlir_op.`pop.global_constant`()\n");
    assert!(
        error.to_string().contains("op requires attribute 'value'"),
        "{error}"
    );
}

#[test]
fn parameter_list_takes_a_packs_raw_list() {
    // `ParameterList[vs.values]` applies upstream's one raw-list parameter,
    // a `comptime` binding of `vs.values` is that list, and a struct's
    // value parameter reads through its type (`S[7].n`).
    ok_std(
        "struct S[n: Int]:\n    def __init__(out self):\n        pass\n\n\ndef f[*vs: Int]() -> Int:\n    comptime raw = vs.values\n    var p = ParameterList[vs.values]()\n    return len(p) + ParameterList[raw].length + S[7].n\n\n\ndef main():\n    print(f[1, 2]())\n",
    );
}

#[test]
fn parameter_list_rejects_explicit_elements() {
    // The pin's `ParameterList[1, 2]` is "unexpected parameter": the list
    // is one raw-list parameter, never its elements.
    let error = err_std("def main():\n    var p = ParameterList[1, 2]()\n    print(len(p))\n");
    assert!(
        error.to_string().contains("unexpected parameter"),
        "{error}"
    );
}

#[test]
fn library_type_parameters_take_their_pascal_case_keywords() {
    // Since upstream `58a4fb708b` the library's type parameters are
    // `PascalCase`: `rebind[DestType=Int](x)`, `ParameterList.of[T=Int]`.
    ok_std(
        "def main():\n    var x = 3\n    print(rebind[DestType=Int](x))\n    print(ParameterList.of[T=Int8, 1, 2]())\n",
    );
    // Neither library overload takes a `dest_type` keyword.
    let error = err_std("def main():\n    var x = 3\n    print(rebind[dest_type=Int](x))\n");
    assert!(
        error
            .to_string()
            .contains("invalid call to 'rebind': no overload matches"),
        "{error}"
    );
    let error = err_std("def main():\n    print(ParameterList.of[type=Int8, 1, 2]())\n");
    assert!(error.to_string().contains("'type'"), "{error}");
}

#[test]
fn parameter_list_rejects_a_spread_pack() {
    // A pack spread is no raw list, as the pin's "cannot be converted from
    // 'ParameterList[values]' to 'KGENParamList[$0]'" says.
    let error = err_std(
        "def f[*vs: Int]() -> Int:\n    var p = ParameterList[*vs]()\n    return len(p)\n\n\ndef main():\n    print(f[1, 2]())\n",
    );
    assert!(
        error
            .to_string()
            .contains("cannot infer type parameter 'T' of 'ParameterList'"),
        "{error}"
    );
}

#[test]
fn raw_parameter_list_is_no_pack() {
    // A raw-list parameter (`raw: _MLIR.KGENParamListType[t]`) and a
    // `comptime` binding of `vs.values` are no value pack: a runtime read of
    // either is rejected, not spelled as a `ParameterList` construction.
    for source in [
        "def f[*vs: Int]():\n    comptime raw = vs.values\n    var x = raw\n    _ = x\n\n\ndef main():\n    f[1, 2]()\n",
        "def f[*vs: Int]():\n    var x = vs.values\n    _ = x\n\n\ndef main():\n    f[1, 2]()\n",
        "from std.builtin.variadics import _MLIR\n\n\ndef h[t: AnyType, //, raw: _MLIR.KGENParamListType[t]]():\n    var x = raw\n    _ = x\n\n\ndef f[*vs: Int]():\n    h[vs.values]()\n\n\ndef main():\n    f[1, 2]()\n",
    ] {
        let error = err_std(source);
        assert!(
            error
                .to_string()
                .contains("a raw parameter list ('KGENParamList["),
            "{error}"
        );
    }
}

#[test]
fn kgen_string_has_a_runtime_form() {
    // A string literal's `.value` and a `!kgen.string` binder are KGEN
    // strings a run-time position reads as values, but a `StringLiteral`
    // does not bind to the binder, and a KGEN string is not `Writable`.
    let alias = "comptime KS = __mlir_type.`!kgen.string`\n\n\n";
    for source in [
        "def main():\n    var x = \"a\".value\n    _ = x\n".to_string(),
        format!(
            "{alias}def g[s: KS]():\n    var x = s\n    _ = x\n\n\ndef main():\n    g[\"a\".value]()\n"
        ),
        format!("{alias}def g[s: KS]():\n    pass\n\n\ndef main():\n    g[\"a\".value]()\n"),
    ] {
        ok_std(&source);
    }
    let literal = err_std(&format!(
        "{alias}def g[s: KS]():\n    pass\n\n\ndef main():\n    g[\"a\"]()\n"
    ));
    assert!(
        literal.to_string().contains("found StringLiteral"),
        "{literal}"
    );
    let printed = err_std("def main():\n    print(\"a\".value)\n");
    assert!(
        printed
            .to_string()
            .contains("does not conform to trait 'Writable'"),
        "{printed}"
    );
}

#[test]
fn comptime_member_read_through_an_instance() {
    // A compile-time value member read through an instance is the member of
    // the instance's type, as `args.size` reads `ParameterList.size`.
    ok_std(
        "struct Foo[k: Int]:\n    comptime K: Int = Self.k + 1\n\n    def __init__(out self):\n        pass\n\n\ndef f[k: Int, *vs: Int]() -> Int:\n    var foo = Foo[k]()\n    comptime n = vs.length\n    return foo.K + n + vs.length\n\n\ndef main():\n    print(f[2, 1, 2, 3]())\n",
    );
}

#[test]
fn comptime_type_member_through_an_instance_is_not_a_value() {
    // Only a value member reads through an instance; an associated type, or
    // a name the type does not declare, is no field of the value.
    for source in [
        "struct Foo:\n    comptime T = Int\n\n    def __init__(out self):\n        pass\n\n\ndef main():\n    var foo = Foo()\n    print(foo.T)\n",
        "struct Foo:\n    comptime K: Int = 1\n\n    def __init__(out self):\n        pass\n\n\ndef main():\n    var foo = Foo()\n    print(foo.J)\n",
    ] {
        let error = err_std(source);
        assert!(error.to_string().contains("has no field"), "{error}");
    }
}

#[test]
fn parameter_list_of_a_non_writable_element_is_not_writable() {
    // `ParameterList` is `Writable` only where its element type is.
    let error = err_std(
        "@fieldwise_init\nstruct Pt(ImplicitlyCopyable):\n    var x: Int\n\n\ndef pts[*ps: Pt]():\n    print(ps)\n\n\ndef main():\n    pts[Pt(1)]()\n",
    );
    assert!(
        error
            .to_string()
            .contains("does not conform to trait 'Writable'"),
        "{error}"
    );
}

#[test]
fn initializer_list_without_a_contextual_type_is_rejected() {
    let error = err("def main():\n    var d = {}\n    print(1)\n");
    assert!(
        error
            .to_string()
            .contains("cannot emit initializer list without a contextual type"),
        "{error}"
    );
}

#[test]
fn leading_dot_bracket_argument_takes_its_parameter_type() {
    let source = "def name_of[d: DType]() -> String:\n    return String(d)\n\ndef twice[n: Int]() -> Int:\n    return n * 2\n\n";
    check_with_std(&format!(
        "{source}def main():\n    print(name_of[.bool]())\n"
    ))
    .expect("a leading-dot DType argument checks");
    let error = check_with_std(&format!(
        "{source}def main():\n    print(twice[.nosuch]())\n"
    ))
    .expect_err("an Int parameter supplies no leading-dot member");
    assert!(
        error
            .to_string()
            .contains("cannot resolve leading '.nosuch'"),
        "{error}"
    );
}

#[test]
fn leading_dot_chain_is_checked_as_its_resolved_construction() {
    let source = "@fieldwise_init\nstruct Color(Copyable, Movable):\n    var value: Int\n\n    @staticmethod\n    def of(v: Int) -> Color:\n        return Color(v)\n\n    def brighten(self) -> Color:\n        return Color(self.value + 100)\n\ndef main():\n    var b: Color = .of(7).brighten()\n    print(b.value)\n";
    let program = checked_with_std(source).expect("a leading-dot chain checks");
    let checked = program.checked();
    let op = |id| {
        checked
            .expression(checked.tables().held(id))
            .map(|expression| &expression.op)
    };
    assert!(
        own_expressions(checked).all(|expression| !matches!(
            &expression.op,
            mojito::checked::CheckedOp::Identifier(name, _) if name == "$contextual"
        )),
        "no checked node is the leading-dot sentinel"
    );
    let object = own_expressions(checked)
        .find_map(|expression| match &expression.op {
            mojito::checked::CheckedOp::MethodCall { object, method, .. }
                if method == "brighten" =>
            {
                Some(*object)
            }
            _ => None,
        })
        .expect("the resolved chain's outer call");
    let declared = own_declaring(checked, "b")[0].binding_ty;
    assert!(
        declared.is_some_and(|ty| spelled(program.context(), ty).contains("Color")),
        "the construction initializes the binding"
    );
    let root = match op(object) {
        Some(mojito::checked::CheckedOp::MethodCall { object, method, .. }) if method == "of" => {
            op(*object)
        }
        other => panic!("the inner call is `.of(7)`: {other:?}"),
    };
    assert!(
        matches!(root, Some(mojito::checked::CheckedOp::Identifier(name, _)) if name == "Color"),
        "the chain is rooted at the base type: {root:?}"
    );
}

#[test]
fn value_parameter_field_read_is_a_parameter_value() {
    let source = "@fieldwise_init\nstruct Q(ImplicitlyCopyable):\n    var a: Int\n\n    def __deinit__(deinit self):\n        pass\n\ndef f[q: Q]():\n    print(q.a)\n\ndef main():\n    f[Q(8)]()\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    let field_reads: Vec<&str> = own_expressions(checked)
        .filter(|expression| matches!(expression.op, CheckedOp::ParamConstant { .. }))
        .map(|expression| &source[expression.span.0..expression.span.1])
        .collect();
    assert!(field_reads.contains(&"q.a"), "{field_reads:#?}");
    let materialized = materialized_temporaries(checked);
    assert!(materialized.is_empty(), "{materialized:#?}");
}

/// The ops of the nodes whose values the program's own code holds in a
/// temporary's hidden slot ([`mojito::checked::ImplicitOp::MaterializeTemporary`]).
fn materialized_temporaries(
    checked: &mojito::checked::CheckedProgram,
) -> Vec<mojito::checked::CheckedOp> {
    own_expressions(checked)
        .filter_map(|expression| match &expression.op {
            mojito::checked::CheckedOp::Implicit {
                op: mojito::checked::ImplicitOp::MaterializeTemporary(_),
                operand,
            } => checked
                .expressions()
                .get(operand.0 as usize)
                .map(|operand| operand.op.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn temporary_field_borrow_materializes_the_temporary() {
    // A borrow of a temporary's field (`V([1]).xs` at `__getitem__`'s
    // `ref self`) materializes the temporary and lends the field inside it,
    // as upstream's `!lit.ref` field projection does; a field of a
    // reference result (`first(h).xs`) is already a place.
    let source = "@fieldwise_init\nstruct V(Copyable, Movable):\n    var xs: List[Int]\n\n@fieldwise_init\nstruct H(Copyable, Movable):\n    var v: V\n\ndef first(ref h: H) -> ref[h.v] V:\n    return h.v\n\n";
    let materialized = |body: &str| {
        let program = checked_with_std(&format!("{source}def main():\n{body}")).expect("check");
        let checked = program.checked();
        materialized_temporaries(checked)
    };
    let temporary = materialized("    print(V([1]).xs[0])\n");
    assert!(
        matches!(
            temporary.as_slice(),
            [mojito::checked::CheckedOp::Call { name, .. }] if name == "V"
        ),
        "{temporary:#?}"
    );
    let reference = materialized("    var h = H(V([1]))\n    print(first(h).xs[0])\n");
    assert!(reference.is_empty(), "{reference:#?}");
}

#[test]
fn value_parameter_field_transfer_is_rejected() {
    let source = "@fieldwise_init\nstruct Q(ImplicitlyCopyable):\n    var a: Int\n    var s: String\n\ndef f[q: Q]():\n    var t = q.s^\n    print(t)\n\ndef main():\n    f[Q(8, \"x\")]()\n";
    assert!(matches!(err_std(source), TypeError::ParameterTransfer));
}

const STRUCT_VALUE_FIELDS: &str = "@fieldwise_init\nstruct G[T: Copyable & Writable & Deinitable](Copyable, Movable):\n    var v: Self.T\n    var s: String\n\n@fieldwise_init\nstruct Outer(Copyable, Movable):\n    var g: G[Int]\n    var name: String\n\ncomptime MO = Outer(G[Int](12, \"inner\"), \"outer\")\n\ndef owns(var s: String):\n    print(s)\n\ndef r(x: G[Int]):\n    print(x.s)\n\n";

/// The parameter constants read as member reads of `field` in `source`, by
/// whether a temporary's slot holds each read
/// ([`mojito::checked::ImplicitOp::MaterializeTemporary`]).
fn folded_field_reads(
    checked: &mojito::checked::CheckedProgram,
    source: &str,
    field: &str,
) -> Vec<bool> {
    let held: std::collections::HashSet<_> = own_expressions(checked)
        .filter_map(|expression| match &expression.op {
            mojito::checked::CheckedOp::Implicit {
                op: mojito::checked::ImplicitOp::MaterializeTemporary(_),
                operand,
            } => Some(*operand),
            _ => None,
        })
        .collect();
    own_expressions(checked)
        .filter(|expression| {
            matches!(expression.op, CheckedOp::ParamConstant { .. })
                && source[expression.span.0..expression.span.1].ends_with(&format!(".{field}"))
        })
        .map(|expression| held.contains(&expression.id))
        .collect()
}

#[test]
fn owned_consumer_of_a_folded_field_takes_it_whole() {
    let source = format!("{STRUCT_VALUE_FIELDS}def main():\n    owns(MO.name)\n");
    let program = checked_with_std(&source).expect("check");
    let checked = program.checked();
    assert_eq!(folded_field_reads(checked, &source, "name"), vec![false]);
}

#[test]
fn field_chain_folds_through_a_generic_struct_value() {
    let source = format!("{STRUCT_VALUE_FIELDS}def main():\n    print(MO.g.s)\n");
    let program = checked_with_std(&source).expect("check");
    let checked = program.checked();
    assert_eq!(folded_field_reads(checked, &source, "s").len(), 1);
}

#[test]
fn folded_field_that_is_not_implicitly_copyable_does_not_cross() {
    let error = check_with_std(&format!("{STRUCT_VALUE_FIELDS}def main():\n    r(MO.g)\n"))
        .expect_err("a G[Int] field does not cross to run time");
    assert!(matches!(error, TypeError::ComptimeCrossing(_)), "{error}");
}

#[test]
fn value_parameter_field_read_requires_an_implicitly_copyable_field() {
    let source = "@fieldwise_init\nstruct In(Copyable):\n    var v: Int\n\n@fieldwise_init\nstruct Q(Copyable):\n    var a: Int\n    var i: In\n\ndef f[q: Q]():\n    var j = q.i\n    print(j.v)\n\ndef main():\n    f[Q(8, In(5))]()\n";
    assert!(matches!(
        err_std(source),
        TypeError::ComptimeCrossing(ty) if ty == "In"
    ));
}

#[test]
fn lifted_module_constant_declared_after_its_reader_is_bound_ahead() {
    // A display constant the check lifts is predeclared before the first
    // body after which its initializer types, and an alias of an applied
    // constant takes its parameter expression rather than naming a type.
    ok_std(
        "def f(x: Int) -> Int:\n    return x * 2\n\ndef main():\n    var d = materialize[D]()\n    print(len(d), len(materialize[E]()), A2)\n\ncomptime D = {\"a\": f(1), \"b\": 3}\ncomptime E = D\ncomptime A = f(2)\ncomptime A2 = A\n",
    );
}

#[test]
fn later_lifted_module_constant_still_reports_its_own_rejection() {
    let source = "def main():\n    print(X)\n\ncomptime X = {\"a\": 1}[\"a\"]\n";
    assert!(matches!(
        err_std(source),
        TypeError::Unsupported(message)
            if message.contains("cannot call raising function in comptime initializer")
    ));
}

#[test]
fn an_installed_declaration_that_does_not_decode_is_reported_where_named() {
    // An importer decodes a declaration's record when a lookup first names
    // it, so a record that does not decode is a failure the lookup reports,
    // and the other declarations still install.
    use mojito::checker::{
        CheckContext, DeclarationInterfaces, InstalledInterfaces, check_program_in,
    };
    let library_path = "/library/widths.mojo";
    let mut library = parse(
        "comptime WIDTH = 4\n\
         def double(x: Int) -> Int:\n    return x\n",
    )
    .expect("parse error");
    mojito::ast::stamp_source(&mut library, library_path);
    let mut building = CheckContext::new();
    building.record_interfaces();
    let mut ctx = registered_context();
    let checked =
        check_program_in(&mut ctx, &library, None, &mut building).expect("the library checks");
    let lowered = module_ops::declared(&mut ctx, &checked);
    let interfaces = building.take_interfaces().expect("the library exports");
    let declarations =
        mojito::dialect::package_declarations::PackageDeclarations::of_records(&ctx, || {
            let mut records = interfaces.records(
                &ctx,
                vec![library_module(library_path)],
                lowered.structs,
                lowered.functions,
                lowered.traits,
            )?;
            records
                .declarations
                .get_mut("WIDTH")
                .expect("the constant's record")
                .residue = vec![0xff; 4];
            Ok(records)
        })
        .expect("the records encode");
    let mut ctx = importing_context(&declarations);
    let package = std::sync::Arc::new(DeclarationInterfaces::new(std::sync::Arc::new(
        declarations,
    )));
    let installed = InstalledInterfaces::reaching(&package, [0]);
    let own = parse("def main():\n    var n: Int = double(2)\n").expect("parse error");
    check_program_in(&mut ctx, &own, Some(&installed), &mut CheckContext::new())
        .expect("an undecodable record nobody names is unread");
    assert_eq!(installed.failures(), [] as [std::string::String; 0]);
    let own = parse("def main():\n    var n: Int = WIDTH\n").expect("parse error");
    let _ = check_program_in(&mut ctx, &own, Some(&installed), &mut CheckContext::new());
    let failures = installed.failures();
    assert!(
        failures.iter().any(|failure| failure.contains("`WIDTH`")),
        "{failures:?}"
    );
}

/// The package of a library declaring `trait Probe` with an overloaded
/// `probe` requirement, one overload defaulted, after `edit` rewrites its
/// lowered trait declarations.
fn overloaded_requirement_package(
    edit: impl FnOnce(&mut Vec<mojito::declaration::DeclaredTrait>),
) -> Result<mojito::dialect::package_declarations::PackageDeclarations, String> {
    let library_path = "/library/probe.mojo";
    let mut library = parse(
        "trait Probe:\n\
         \x20   def probe(self) -> Int: ...\n\
         \x20   def probe(self, x: Int) -> Int:\n        return x\n\
         def total[T: Probe](t: T) -> Int:\n    _ = t.probe()\n    return t.probe(2)\n",
    )
    .expect("parse error");
    mojito::ast::stamp_source(&mut library, library_path);
    let mut building = mojito::checker::CheckContext::new();
    building.record_interfaces();
    let mut ctx = registered_context();
    let checked = mojito::checker::check_program_in(&mut ctx, &library, None, &mut building)
        .expect("the library checks");
    let mut lowered = module_ops::declared(&mut ctx, &checked);
    edit(&mut lowered.traits);
    let interfaces = building.take_interfaces().expect("the library exports");
    mojito::dialect::package_declarations::PackageDeclarations::of_records(&ctx, || {
        interfaces.records(
            &ctx,
            vec![library_module(library_path)],
            lowered.structs,
            lowered.functions,
            lowered.traits,
        )
    })
}

/// A context holding a table of the types the package `declarations` holds,
/// as an importer's does before its first lookup.
fn importing_context(
    declarations: &mojito::dialect::package_declarations::PackageDeclarations,
) -> mojito::dialect::pliron::context::Context {
    let mut ctx = registered_context();
    declarations
        .section()
        .expect("the package holds a section")
        .attach(&mut ctx);
    ctx
}

#[test]
fn a_library_trait_s_overloaded_requirement_is_found_by_lookup() {
    // A lookup of `Trait.method` finds every requirement its trait
    // declares, defaulted or not, as upstream's trait declares each.
    use mojito::symbol::OverloadLookup;
    let package =
        std::sync::Arc::new(overloaded_requirement_package(|_| {}).expect("the library packages"));
    let reached = mojito::checked_package::PackageScope::new(
        package.clone(),
        std::sync::Arc::from([true]),
        mojito::dialect::package_declarations::ReachedFailures::default(),
    );
    assert!(reached.method_is_overloaded("Probe.probe", 0));
    assert!(reached.method_is_overloaded("Probe.probe", 1));
    assert!(!reached.method_is_overloaded("Probe.probe", 2));
    let unreached = mojito::checked_package::PackageScope::new(
        package,
        std::sync::Arc::from([false]),
        mojito::dialect::package_declarations::ReachedFailures::default(),
    );
    assert!(!unreached.method_is_overloaded("Probe.probe", 0));
    assert!(!unreached.method_is_overloaded("Probe.probe", 1));
}

#[test]
fn a_library_trait_whose_lowered_requirements_differ_is_refused() {
    let refused = overloaded_requirement_package(|traits| {
        for declared in traits
            .iter_mut()
            .filter(|declared| declared.declaration.name == "Probe")
        {
            declared.declaration.requirements.truncate(1);
            declared.requirements.truncate(1);
        }
    })
    .expect_err("the build refuses the library");
    assert!(refused.contains("overloads of `Probe.probe`"), "{refused}");
}

#[test]
fn an_installed_module_interface_checks_like_its_statements() {
    // A package build's check exports each library declaration's interface;
    // an importer's check resolves those it looks up and checks its own
    // statements alone, with the same verdicts the whole program gets.
    use mojito::checker::{
        CheckContext, DeclarationInterfaces, InstalledInterfaces, check_program_in,
    };
    let library_path = "/library/shapes.mojo";
    let mut library = parse(
        "comptime WIDTH = 4\n\
         def double(x: Int) -> Int:\n    return x\n\
         def unused(x: Int) -> Int:\n    return x\n\
         trait Shape:\n    def area(self) -> Int: ...\n\
         struct Square(Shape):\n    var side: Int\n\
         \x20   def __init__(out self, side: Int):\n        self.side = side\n\
         \x20   def area(self) -> Int:\n        return self.side\n",
    )
    .expect("parse error");
    mojito::ast::stamp_source(&mut library, library_path);
    let mut building = CheckContext::new();
    building.record_interfaces();
    let mut ctx = registered_context();
    let checked =
        check_program_in(&mut ctx, &library, None, &mut building).expect("the library checks");
    let lowered = module_ops::declared(&mut ctx, &checked);
    let interfaces = building.take_interfaces().expect("the library exports");
    let declarations =
        mojito::dialect::package_declarations::PackageDeclarations::of_records(&ctx, || {
            interfaces.records(
                &ctx,
                vec![library_module(library_path)],
                lowered.structs,
                lowered.functions,
                lowered.traits,
            )
        })
        .expect("the records encode");
    let mut ctx = importing_context(&declarations);
    let package = std::sync::Arc::new(DeclarationInterfaces::new(std::sync::Arc::new(
        declarations,
    )));
    let reaching = || InstalledInterfaces::reaching(&package, [0]);
    assert_eq!(
        reaching().decoded(),
        0,
        "installing decodes no declaration's record"
    );
    let own = parse(
        "def total[T: Shape](shape: T) -> Int:\n    return double(shape.area())\n\
         def main():\n    var s = Square(WIDTH)\n    var n: Int = total(s)\n",
    )
    .expect("parse error");
    let installed = reaching();
    check_program_in(&mut ctx, &own, Some(&installed), &mut CheckContext::new())
        .expect("the importer checks against the interface");
    assert_eq!(installed.failures(), [] as [std::string::String; 0]);
    assert!(
        installed.decoded() < 5,
        "a declaration the importer never names stays undecoded"
    );
    let wrong = parse("def main():\n    var n: Int = double(Square(1))\n").expect("parse error");
    let whole = check(&[library.clone(), wrong.clone()].concat()).expect_err("rejected whole");
    let installed = check_program_in(
        &mut ctx,
        &wrong,
        Some(&reaching()),
        &mut CheckContext::new(),
    )
    .expect_err("rejected installed");
    assert_eq!(installed.to_string(), whole.to_string());
}

/// The module-table row of the library module `path`, as a package build's
/// link records it.
fn library_module(path: &str) -> mojito::dialect::package_declarations::PackagedModule {
    mojito::dialect::package_declarations::PackagedModule {
        name: "library".to_string(),
        canonical: path.to_string(),
        path: path.to_string(),
        link: Vec::new(),
    }
}

#[test]
fn module_integer_constants_fold_once_as_at_the_pin() {
    // The check folds a module constant exactly, with the one folder: `//`
    // floors toward the divisor's sign and shifts fold; a true division,
    // `IntLiteral.__truediv__`'s `FloatLiteral`, folds no integer.
    let program =
        mojito::parse("comptime A = 7 // -2\ncomptime B = 1 << 3\n").expect("parse error");
    let checked =
        mojito::checker::check_program(&mut registered_context(), &program).expect("checks");
    let constants = checked.constants();
    assert_eq!(constants.get("A"), Some(mojito::IntLiteral::from(-4_i64)));
    assert_eq!(constants.get("B"), Some(mojito::IntLiteral::from(8_i64)));
    let program = checked_with_std("comptime C = 1 / 2\n").expect("checks");
    let checked = program.checked();
    assert_eq!(checked.constants().get("C"), None);
}

#[test]
fn scalar_construction_from_a_literal_binds_the_declared_initializer() {
    // `UInt(7)` binds `SIMD`'s declared `__init__(IntLiteral)`, as at the
    // pin, rather than materializing the literal by a checker rule.
    let program = checked_with_std("def main():\n    print(UInt(7))\n").expect("check");
    let (ctx, checked) = (program.context(), program.checked());
    assert!(!own_expressions(checked).any(|expression| {
        matches!(
            expression.op,
            CheckedOp::Implicit {
                op: ImplicitOp::Materialize { .. },
                ..
            }
        )
    }));
    assert!(
        own_expressions(checked).any(|expression| expression.ty.is_some_and(|ty| ty.is_uint(ctx)))
    );
}

#[test]
fn an_implicit_conversion_materializes_its_literal_source_at_the_parameter() {
    // Upstream converts `5` to the constructor's `Int` parameter
    // (`#pop.int_literal_convert`) before calling the `@implicit` `__init__`.
    let source = "struct Tag(ImplicitlyCopyable):\n    var v: Int\n    @implicit\n    def __init__(out self, v: Int):\n        self.v = v\n\
                  def g(t: Tag):\n    print(t.v)\n\
                  def main():\n    g(5)\n";
    let program = checked_with_std(source).expect("check");
    let (ctx, checked) = (program.context(), program.checked());
    assert!(own_expressions(checked).any(|expression| {
        matches!(
            &expression.op,
            CheckedOp::Implicit {
                op: ImplicitOp::Construct(conversion),
                ..
            } if conversion.source_literal.is_some_and(|ty| ty.is_int(ctx))
        )
    }));
}

#[test]
fn a_nonmaterializable_value_materializes_before_the_parameter_types_constructor() {
    // Upstream materializes the literal to `String`, then converts the
    // `String` through `Optional[String]`'s `@implicit __init__(T)`.
    let source = "def g(x: Optional[String]):\n    print(x.value())\n\
                  def f[x: Optional[String] = None]():\n    if x:\n        print(x.value())\n\
                  def main():\n    g(\"a\")\n    f[\"a\"]()\n";
    let program = checked_with_std(source).expect("check");
    let (ctx, checked) = (program.context(), program.checked());
    assert!(own_expressions(checked).any(|expression| {
        matches!(
            &expression.op,
            CheckedOp::Implicit {
                op: ImplicitOp::Construct(conversion),
                ..
            } if conversion
                .materialization
                .as_ref()
                .is_some_and(|materialization| materialization.ty.is_nominal_string(ctx))
        )
    }));
}

#[test]
fn a_nonmaterializable_value_without_a_target_constructor_does_not_convert() {
    // `Big` declares no `@implicit` constructor from `Lit`, so `Lit(4)`
    // cannot become the `Big` that `Optional[Big]` converts from.
    let error = err_std(
        "struct Big(Copyable, Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n\
         @fieldwise_init\n@__nonmaterializable(Big)\nstruct Lit(TrivialRegisterPassable):\n    var k: Int\n\
         def g(x: Optional[Big]):\n    pass\n\
         def main():\n    g(Lit(4))\n",
    );
    assert!(
        error
            .to_string()
            .contains("expected Optional[Big], found Lit"),
        "{error}"
    );
}

#[test]
fn an_implicit_conversion_of_a_run_time_value_materializes_no_literal() {
    let source = "struct Tag(ImplicitlyCopyable):\n    var v: Int\n    @implicit\n    def __init__(out self, v: Int):\n        self.v = v\n\
                  def g(t: Tag):\n    print(t.v)\n\
                  def main():\n    var n = 5\n    g(n)\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    assert!(!own_expressions(checked).any(|expression| {
        matches!(
            &expression.op,
            CheckedOp::Implicit {
                op: ImplicitOp::Construct(conversion),
                ..
            } if conversion.source_literal.is_some()
        )
    }));
}

#[test]
fn trait_valued_parameters_bind_traits_their_bound_accepts() {
    ok_std(
        "def g[Tr: type_of(Movable) = Copyable]() -> Int:\n    return 1\n\
         def f[Tr: type_of(Copyable)]() -> Int:\n    return g[Tr]()\n\
         def main():\n    print(g(), g[ImplicitlyCopyable](), g[Tr=Copyable & Hashable]())\n\
         \x20   print(f[Copyable]())\n",
    );
}

#[test]
fn trait_valued_parameters_reject_what_their_bound_does_not_accept() {
    let rejects = |argument: &str, found: &str| {
        let error = err_std(&format!(
            "def g[Tr: type_of(Copyable)]():\n    pass\ndef main():\n    g[{argument}]()\n"
        ));
        assert!(
            matches!(&error, TypeError::ParamValueType { found: f, .. } if f == found),
            "{error:?}"
        );
    };
    rejects("Movable", "AnyTrait[Movable]");
    rejects("Int", "AnyStruct[Int]");
    rejects("3", "IntLiteral[3]");
    assert!(matches!(
        err_std("def g[Tr: type_of(AnyType)]():\n    var x = Tr\ndef main():\n    g[Copyable]()\n"),
        TypeError::DynamicTypeValue(_)
    ));
    ok_std("def main():\n    var x = 3\n    var y: type_of(x) = 4\n");
}

#[test]
fn type_of_is_the_value_type_and_rejects_what_has_no_type_yet() {
    ok_std(
        "def main():\n    var x = 3\n    comptime T = type_of(x)\n    var y: List[type_of(x)] = [x]\n\
         \x20   var z: T = 4\n    print(T == Int, len(y), z)\n",
    );
    let unsupported = |source: &str, gap: &str| {
        let error = err_std(source);
        assert!(
            matches!(&error, TypeError::Unsupported(message) if message.contains(gap)),
            "{error:?}"
        );
    };
    // A literal's type is its value-carrying `IntLiteral[3]`.
    ok_std("def main():\n    var y: type_of(3) = 3\n");
    unsupported(
        "def main():\n    comptime T = type_of(Int)\n",
        "'type_of' of a type",
    );
    ok_std(
        "def f(x: Int, y: type_of(x)) -> type_of(x):\n    return x\ndef main():\n    print(f(1, 2))\n",
    );
    assert!(matches!(
        err_std("def f(y: type_of(x), x: Int) -> Int:\n    return x\ndef main():\n    print(f(1, 2))\n"),
        TypeError::UndefinedVariable(name) if name == "x"
    ));
    assert!(matches!(
        err_std("comptime N = 4\ndef main():\n    var x: N = 4\n"),
        TypeError::TypeMismatch { expected, found, .. } if expected == "a type" && found == "a value"
    ));
}

#[test]
fn trait_parameter_bounds_check_the_bound_trait_at_the_use() {
    ok_std(
        "def g[Tr: type_of(AnyType), //, *Ts: Tr]() -> Int:\n    return Ts.length\n\
         def h[Tr: type_of(Copyable), //, T: Tr](x: T) -> Int:\n    var y = x.copy()\n    return 1\n\
         def main():\n    print(g[Tr=Copyable & Hashable, Int, String](), h[Tr=Copyable](3))\n",
    );
    let rejects = |call: &str, param: &str| {
        let error = err_std(&format!(
            "struct NC:\n    def __init__(out self):\n        pass\n\
             def g[Tr: type_of(AnyType), //, T: Tr]() -> Int:\n    return 1\n\
             def p[Tr: type_of(AnyType), //, *Ts: Tr]() -> Int:\n    return 1\n\
             def main():\n    print({call})\n"
        ));
        assert!(
            matches!(&error, TypeError::ParamValueType { param: p, expected, found, .. }
                if p == param && expected == "Copyable" && found == "AnyStruct[NC]"),
            "{error:?}"
        );
    };
    rejects("g[Tr=Copyable, NC]()", "T");
    rejects("p[Tr=Copyable, Int, NC]()", "Ts");
}

#[test]
fn raw_lists_of_traits_solve_and_convert_their_trait_binder() {
    let program = |body: &str| {
        format!(
            "from std.builtin.variadics import _MLIR\n\
             struct L[Tr: type_of(Copyable), //, values: _MLIR.KGENParamListType[Tr]]:\n\
             \x20   def __init__(out self):\n        pass\n\
             struct A[Tr: type_of(AnyType), //, values: _MLIR.KGENParamListType[Tr]]:\n\
             \x20   def __init__(out self):\n        pass\n{body}\
             def main():\n    pass\n"
        )
    };
    ok_std(&program(
        "def f[*Ts: Copyable]():\n    var a: L[Tr=Copyable, Ts.values] = L[Ts.values]()\n\
         \x20   _ = A[Tr=AnyType, Ts.values]()\n",
    ));
    for (body, from) in [
        (
            "def f[*Ts: AnyType]():\n    _ = L[Ts.values]()\n",
            "KGENParamList[AnyType]",
        ),
        (
            "def f[*vs: Int]():\n    _ = A[vs.values]()\n",
            "KGENParamList[Int]",
        ),
    ] {
        let error = err_std(&program(body));
        assert!(
            matches!(&error, TypeError::ParamListConversion { from: f, .. } if f == from),
            "{error:?}"
        );
    }
}

#[test]
fn comptime_assert_licenses_what_it_states_for_the_rest_of_its_block() {
    // As at the pin, a `comptime assert` makes its condition known below it:
    // the conformances its `conforms_to` atoms under `and` prove, and the
    // propositions its conjuncts state, which a callee's `where` reads.
    ok_std(
        "def f[T: AnyType](x: T):\n    comptime assert conforms_to(T, Writable) and True\n    print(x)\n\ndef main():\n    f(1)\n",
    );
    ok_std(
        "struct Box[T: AnyType]:\n    def show(self, x: Self.T):\n        comptime assert conforms_to(Self.T, Writable), \"box\"\n        print(x)\n    def __init__(out self):\n        pass\n\ndef main():\n    Box[Int]().show(5)\n",
    );
    let callee = "def g[n: Int]() where n >= 0:\n    print(n)\n\n";
    for body in [
        "    comptime assert n >= 0, \"nonneg\"\n    g[n]()\n",
        "    comptime assert n >= 0 and n < 10, \"range\"\n    g[n]()\n",
        // A `comptime if` arm knows its condition the same way.
        "    comptime if n >= 0:\n        g[n]()\n",
    ] {
        ok_std(&format!(
            "{callee}def f[n: Int]():\n{body}\ndef main():\n    f[3]()\n"
        ));
    }
}

#[test]
fn comptime_assert_proves_nothing_before_it_or_outside_its_block() {
    for body in [
        "    print(x)\n    comptime assert conforms_to(T, Writable)\n",
        "    if b:\n        comptime assert conforms_to(T, Writable)\n    print(x)\n",
        "    comptime assert not conforms_to(T, Writable) or True\n    print(x)\n",
    ] {
        let error = err_std(&format!(
            "def f[T: AnyType](x: T, b: Bool):\n{body}\ndef main():\n    f(1, True)\n"
        ))
        .to_string();
        assert!(
            error.contains("does not conform to trait 'Writable'"),
            "{body:?}: {error}"
        );
    }
    let error = err_std(
        "def g[n: Int]() where n >= 0:\n    print(n)\n\ndef f[n: Int]():\n    g[n]()\n\ndef main():\n    f[3]()\n",
    )
    .to_string();
    assert!(error.contains("lacking evidence"), "{error}");
}

#[test]
fn symbolic_conformance_is_unproven_not_violated() {
    // A trait a parameter's bound neither provides nor excludes is unknown:
    // the constraint lacks evidence rather than evaluating to False.
    for source in [
        "def f[T: Copyable & Hashable & Equatable](x: T):\n    var d = {1: x.copy()}\n\ndef main():\n    f(1)\n",
        "def g[T: AnyType]() where not conforms_to(T, Copyable):\n    print(\"g\")\n\ndef f[T: AnyType]():\n    g[T]()\n\ndef main():\n    f[Int]()\n",
    ] {
        let error = err_std(source).to_string();
        assert!(error.contains("lacking evidence"), "{source:?}: {error}");
    }
    // The unknown conformance stays one proposition, so a caller assuming
    // the callee's clause discharges it.
    ok_std(
        "def g[T: AnyType]() where conforms_to(T, Copyable) or conforms_to(T, Movable):\n    print(\"g\")\n\ndef f[T: AnyType]() where conforms_to(T, Copyable) or conforms_to(T, Movable):\n    g[T]()\n\ndef main():\n    f[Int]()\n",
    );
    // A closed type's missing conformance is still violated.
    let movable = "struct M(Movable):\n    var v: Int\n\n    def __init__(out self, v: Int):\n        self.v = v\n\n";
    let error = err_std(&format!(
        "{movable}def main():\n    var d = {{1: M(1)}}\n    print(len(d))\n"
    ))
    .to_string();
    assert!(error.contains("violated constraint"), "{error}");
}

#[test]
fn comptime_assert_rejects_a_dynamic_condition_and_accepts_a_computed_message() {
    let dynamic =
        err_std("def main():\n    var x = 3\n    comptime assert x == 3, \"rt\"\n").to_string();
    assert!(
        dynamic.contains("cannot use a dynamic value in 'comptime assert' expression"),
        "{dynamic}"
    );
    // A message is any compile-time string over the parameters in scope.
    ok_std("def f[n: Int]():\n    comptime assert n > 0, String(\"n is \", n)\n");
}

#[test]
fn comptime_call_of_a_nested_def_needs_one_that_captures_nothing() {
    // A nested `def` that captures nothing is the pin's generator over the
    // enclosing parameters, so a local `comptime` may call it.
    ok_std(
        "def outer[n: Int]():\n    def mk() -> Int:\n        return n * 2\n\n    comptime t = mk()\n    print(t)\n\ndef main():\n    outer[3]()\n",
    );
    for source in [
        "def main():\n    var x = 3\n\n    def mk() {imm x} -> Int:\n        return x\n\n    comptime t = mk()\n    print(t)\n",
        "def main():\n    def mk() -> Int:\n        return 7\n\n    var f = mk\n    comptime t = f()\n    print(t)\n",
    ] {
        let error = err_std(source).to_string();
        assert!(
            error.contains("cannot use a dynamic value in comptime initializer"),
            "{source:?}: {error}"
        );
    }
}

#[test]
fn comptime_assert_reads_a_values_type_parameter_but_not_its_field() {
    // `x.dtype` and `x.length` are parameters of `x`'s type, which the
    // value only types, so a compile-time test may read them.
    ok_std(
        "def k[dtype: DType, //](x: SIMD[dtype, _]):\n    comptime assert x.dtype == .bool or x.dtype.is_numeric(), \"w\"\n    comptime assert x.length > 0, \"w\"\n\ndef c(x: SIMD[DType.int32, 2]):\n    comptime assert x.dtype == DType.int32, \"w\"\n\ndef main():\n    k(SIMD[DType.int32, 2](1, 2))\n    c(SIMD[DType.int32, 2](1, 2))\n",
    );
    let field = err_std(
        "struct S:\n    var a: Int\n\n    def __init__(out self, a: Int):\n        self.a = a\n\ndef k(s: S):\n    comptime assert s.a > 0, \"w\"\n\ndef main():\n    k(S(1))\n",
    )
    .to_string();
    assert!(
        field.contains("cannot use a dynamic value in 'comptime assert' expression"),
        "{field}"
    );
}

#[test]
fn keyword_ref_constructor_argument_lends_like_a_positional_one() {
    // A keyword-only `ref [Self.o] to` lends its argument's place to the
    // constructed value, recorded by the argument's keyword source.
    let source = "struct H[o: MutOrigin](ImplicitlyCopyable):\n    var r: Pointer[Int, Self.o]\n\n    def __init__(out self, *, ref[Self.o] to: Int):\n        self.r = Pointer(to=to)\n\ndef main():\n    var x = 4\n    var h = H(to=x)\n    print(h.r[])\n";
    let program = checked_with_std(source).expect("check");
    let checked = program.checked();
    assert!(own_expressions(checked).any(|expression| {
        expression
            .op
            .callee()
            .and_then(|callee| callee.borrowed_arguments.as_deref())
            == Some(&[(mojito::checked::CheckedCallArgumentSource::Keyword(0), true)])
    }));
}

#[test]
fn write_to_through_a_bound_or_on_simd_calls_the_member() {
    // `SIMD`'s `write_to` and `write_repr_to` are declared Mojo members, so
    // a direct call on a sized scalar is a method call, and a call through a
    // `Writable` bound is the requirement's, which the elaborator resolves
    // to the conformer's witness.
    let program = checked_with_std(
        "def show[T: Writable](x: T, mut s: String):\n    x.write_to(s)\n\ndef main():\n    var s = String()\n    Int8(4).write_to(s)\n    Float32(1.5).write_repr_to(s)\n    show(3, s)\n",
    )
    .expect("check");
    let checked = program.checked();
    let called = |method: &str| {
        own_expressions(checked).any(|expression| {
            matches!(&expression.op, mojito::checked::CheckedOp::MethodCall { method: called, .. } if called == method)
        })
    };
    assert!(called("write_to"), "the bound receiver calls the member");
    assert!(called("write_repr_to"), "a SIMD receiver calls the member");
}

#[test]
fn pointer_write_overwrites_only_a_trivially_deinitable_pointee() {
    ok_std(
        "def main():\n    var xs: List[UInt8] = [1, 2]\n    xs.unsafe_ptr().unsafe_offset(1).write(7)\n    print(xs[1])\n",
    );
    let error = err_std(
        "def main():\n    var xs: List[String] = [\"a\"]\n    xs.unsafe_ptr().write(\"b\")\n",
    );
    assert!(
        error.to_string().contains("violated constraint")
            && error.to_string().contains("IsTriviallyDeinitable[U]"),
        "{error}"
    );
}

/// A compile-time call passes a `ref` parameter its argument stored in
/// compile-time memory, but a `mut` parameter takes no compile-time value:
/// the pin rejects the temporary it would mutate.
#[test]
fn compile_time_application_takes_ref_but_not_mut_parameters() {
    let program = |convention: &str| {
        format!(
            "def bc({convention} s: String) -> Int:\n    return s.byte_length()\n\nstruct H[n: Int]:\n    comptime m = bc(String(\"ab\")) + Self.n\n\ndef main():\n    print(H[1].m)\n"
        )
    };
    check_with_std(&program("ref")).expect("a `ref` parameter applies");
    check_with_std(&program("mut")).expect_err("a `mut` parameter applies no call");
}

/// A literal operator's declared dunder (`-x`, `x / 2`) keeps a symbolic
/// operand's attribute, as the dunder's signature computes it: `type_of(-x)`
/// over `x: IntLiteral[_]` is `IntLiteral[0 - x.value]`, which no other
/// literal value converts to.
#[test]
fn a_literal_operator_type_carries_a_symbolic_attribute() {
    check_with_std(
        "def neg(x: IntLiteral[_]) -> type_of(-x):\n    return {}\n\
         def half(x: IntLiteral[_]) -> type_of(x / 2):\n    return {}\n\
         def main():\n    _ = neg(3)\n    _ = half(3)\n",
    )
    .expect("a literal operator type over a symbolic literal checks");
    let error = check_with_std(
        "def h(x: IntLiteral[_]):\n    var a: type_of(-x) = 2\n    _ = a\n\
         def main():\n    h(3)\n",
    )
    .expect_err("a literal of another value does not convert");
    assert!(
        error.to_string().contains("cannot implicitly convert"),
        "{error}"
    );
}

/// A compile-time call of a `SIMD` receiver's non-builtin method in a
/// signature is that method's application, as the pin's is, `Self._T[k]`
/// results included; a `mut self` member takes no compile-time receiver.
#[test]
fn simd_member_call_in_signature_is_an_application() {
    let applied = "struct T[n: Int32]:\n    def __init__(out self):\n        pass\n\ndef use[v: SIMD[DType.int32, 4]](var t: T[v.reduce_add()], var u: T[v.reduce_max()]):\n    print(v[0])\n";
    check_with_std(applied).expect("a SIMD member call in a signature applies");
    let mutating = "struct T[n: Int32]:\n    def __init__(out self):\n        pass\n\ndef use[v: SIMD[DType.int32, 1]](var t: T[v.__iadd__(v)]):\n    print(v)\n";
    check_with_std(mutating).expect_err("a `mut self` member is no application");
}

const CALLABLE_STRUCT: &str = "def seven() -> Int:\n    return 7\ndef eight() -> Int:\n    return 8\nstruct S[f: def() thin -> Int](Movable):\n    var x: Int\n    def __init__(out self, x: Int):\n        self.x = x\n";

#[test]
fn struct_callable_parameter_instance_carries_function_symbol() {
    // `S[seven]` is keyed by the function's symbol, as the pin's
    // `S[#kgen.func.symbol<@seven>]`, so it is not `S[eight]`.
    let source = format!("{CALLABLE_STRUCT}def main():\n    var s = S[seven](1)\n");
    let program = checked_with_std(&source).expect("check");
    let (ctx, checked) = (program.context(), program.checked());
    let is_seven = |key: ParamKey| {
        (key.dyn_cast::<FuncSymbolAttr>(ctx))
            .is_some_and(|held| held.symbol == "seven" && held.arguments.is_empty())
    };
    assert!(own_expressions(checked).any(|expression| {
        let instance = (expression.ty).and_then(|ty| ty.dyn_cast::<StructType>(ctx));
        instance.is_some_and(|instance| {
            instance.symbol == "S"
                && matches!(instance.args.as_slice(), [argument]
                    if argument.as_constant(ctx).is_some_and(is_seven))
        })
    }));
    let e = err(&format!(
        "{CALLABLE_STRUCT}def take(s: S[seven]):\n    pass\ndef main():\n    take(S[eight](1))\n"
    ));
    assert!(matches!(e, TypeError::TypeMismatch { .. }), "got {e:?}");
}

#[test]
fn rejects_bare_struct_callable_parameter() {
    // Inside the struct the parameter is `Self.f`, called or read.
    for body in ["return self.x + f()", "var h = f\n        return h()"] {
        let e = err(&format!(
            "{CALLABLE_STRUCT}    def get(self) -> Int:\n        {body}\n"
        ));
        assert_eq!(e, TypeError::UnqualifiedStructParam("f".into()));
    }
}

#[test]
fn struct_param_list_declares_origin_binders_in_place() {
    // The struct's list holds its origin and that origin's `mut` binder in
    // declared order, each at the slot of its position, with the implicit
    // infer-only `_mlir_origin` binder the origin's type leaves unbound ahead
    // of it, as upstream's declares them; an instance still binds only `n`
    // by position.
    let source = "struct W[mut: Bool, //, origin: Origin[mut=mut], n: Int]:\n    var x: Int\n\n    def __init__(out self, x: Int):\n        self.x = x\n\n    def get(self) -> Int:\n        return Self.n + self.x\n\ndef main():\n    var a = 1\n    print(W[origin_of(a), 4](3).get())\n";
    let checked = checked_source_with_std(source, "origin_binders.mojo").expect("check");
    let module = checked
        .statements()
        .iter()
        .find_map(|statement| match &statement.kind {
            mojito::ast::StmtKind::Struct { name, .. } if name == "W" => {
                Some(statement.module.clone())
            }
            _ => None,
        })
        .expect("W");
    let decls = declared_params(
        &checked,
        &mojito::checked::GenericSite::Struct {
            module,
            declaration: "W".to_string(),
        },
    );
    let [
        mutability @ Declared {
            decl: DeclExtra::Value { .. },
            infer_only: true,
            ..
        },
        raw @ Declared {
            decl: DeclExtra::Origin { lit: true, .. },
            infer_only: true,
            ..
        },
        o @ Declared {
            decl:
                DeclExtra::Origin {
                    mlir_origin: OptionalBinder::Some(named),
                    ..
                },
            mutability: Some(DeclaredMutability::Binder(binder)),
            ..
        },
        n @ Declared {
            decl: DeclExtra::Value { .. },
            ..
        },
    ] = decls.as_slice()
    else {
        panic!("mut, _mlir_origin, origin, n in declared order: {decls:?}");
    };
    assert_eq!(*binder, mutability.id);
    assert_eq!((named.owner.as_str(), named.slot), ("W", 1));
    assert_eq!((raw.slot(), o.slot(), n.slot()), (1, 2, 3));
    assert_eq!(argument_names(&decls), ["n"]);
}

#[test]
fn raw_origin_binders_classify_as_lit_origins() {
    // A binder typed by upstream's `!lit.origin<m>` (`_LitOriginTypeOfMut`)
    // is an origin binder holding the raw attribute, its mutability the
    // `Bool` binder it names, as `Origin`'s `_mlir_origin` is; a non-`Bool`
    // mutability is the binding's mismatch, as at the pin.
    let source = "from std.origin import _LitOriginTypeOfMut\n\nstruct R[mut: Bool, raw: _LitOriginTypeOfMut[mut], //]:\n    def __init__(out self):\n        pass\n\ndef main():\n    var x = 1\n    comptime T = R[raw=origin_of(x)._mlir_origin]\n    print(T.mut)\n";
    let checked = checked_source_with_std(source, "raw_origin_binders.mojo").expect("check");
    let module = checked
        .statements()
        .iter()
        .find_map(|statement| match &statement.kind {
            mojito::ast::StmtKind::Struct { name, .. } if name == "R" => {
                Some(statement.module.clone())
            }
            _ => None,
        })
        .expect("R");
    let decls = declared_params(
        &checked,
        &mojito::checked::GenericSite::Struct {
            module,
            declaration: "R".to_string(),
        },
    );
    let [
        mutability @ Declared {
            decl: DeclExtra::Value { .. },
            ..
        },
        Declared {
            decl: DeclExtra::Origin { lit: true, .. },
            mutability: Some(DeclaredMutability::Binder(binder)),
            ..
        },
    ] = decls.as_slice()
    else {
        panic!("mut, then a raw origin binder: {decls:?}");
    };
    assert_eq!(*binder, mutability.id);

    let rejected = "from std.origin import _LitOriginTypeOfMut\n\nstruct R[n: Int, raw: _LitOriginTypeOfMut[n], //]:\n    def __init__(out self):\n        pass\n\ndef main():\n    print(1)\n";
    let error = checked_source_with_std(rejected, "raw_origin_non_bool.mojo")
        .map(|_| ())
        .expect_err("a non-Bool raw origin mutability");
    assert!(
        error.to_string().contains("expected Bool, found Int"),
        "{error}"
    );
}

#[test]
fn named_origins_are_declared_origin_values() {
    // Upstream's named origins are `std.origin` values built from a raw
    // attribute: a value read, an origin slot, an alias of one, and a
    // generic one applied all resolve through the declaration, and an
    // `OriginSet` binder is classified by its declared `!lit.origin.set`
    // type.
    let source = "comptime MyO = MutUntrackedOrigin\n\nstruct S[mut: Bool, //, o: Origin[mut=mut]]:\n    def __init__(out self):\n        pass\n\ndef f[os: OriginSet]():\n    pass\n\ndef main():\n    var a = S[MyO]()\n    var b = S[UntrackedOrigin[mut=False]]()\n    var c = S[MutAnyOrigin]()\n    print(ImmStaticOrigin.mut, AnyOrigin[mut=True].mut)\n";
    let checked = checked_source_with_std(source, "named_origins.mojo").expect("check");
    let statement = checked
        .statements()
        .iter()
        .find(|statement| {
            matches!(&statement.kind, mojito::ast::StmtKind::Def { name, .. } if name == "f")
        })
        .expect("def 'f'");
    let decls = declared_params(
        &checked,
        &mojito::checked::GenericSite::Function {
            module: statement.module.clone(),
            declaration: statement.span,
            syntax: statement.syntax_id,
        },
    );
    assert!(
        matches!(
            decls.as_slice(),
            [Declared {
                mutability: Some(DeclaredMutability::Set),
                ..
            }]
        ),
        "{decls:?}"
    );
}

#[test]
fn origin_values_outside_the_named_ones_are_rejected() {
    // Another raw origin attribute, a generic named origin left unapplied,
    // and one whose `mut` is symbolic are each rejected explicitly.
    let rejected = |body: &str, file: &str, expected: &str| {
        let source = format!(
            "struct S[mut: Bool, //, o: Origin[mut=mut]]:\n    def __init__(out self):\n        pass\n\n{body}"
        );
        let error = checked_source_with_std(&source, file)
            .map(|_| ())
            .expect_err(file);
        assert!(error.to_string().contains(expected), "{file}: {error}");
    };
    rejected(
        "comptime A = Origin[_mlir_origin=__mlir_attr[`#lit.origin.field<#lit.static.origin : !lit.origin<false>, \"other\"> : !lit.origin<false>`]]()\n\ndef main():\n    print(A.mut)\n",
        "other_origin_attribute.mojo",
        "is outside the subset",
    );
    rejected(
        "def main():\n    var s = S[UntrackedOrigin]()\n",
        "unapplied_named_origin.mojo",
        "a generator over [mut] that is not applied",
    );
    rejected(
        "def f[m: Bool]():\n    var s = S[UntrackedOrigin[mut=m]]()\n\ndef main():\n    f[True]()\n",
        "symbolic_named_origin.mojo",
        "whose mutability is symbolic",
    );
}

#[test]
fn alias_typed_origin_binders_classify_as_origins() {
    use DeclaredMutability::{Binder, Fixed};

    // A binder typed by an alias of `Origin` is an origin binder, as
    // upstream resolves the alias like any other type: an imported alias,
    // the program's own, and a parameterized one applied to a fixed
    // mutability or to a sibling `mut` binder.
    let source = "comptime M = Origin[mut=True]\ncomptime O[m: Bool] = Origin[mut=m]\n\ndef f[o1: ImmOrigin, o2: M, o3: O[False], mm: Bool, //, o4: O[mm]](a: Pointer[Int, o1], b: Pointer[Int, o2], c: Pointer[Int, o3], d: Pointer[Int, o4]) -> Int:\n    return a[] + b[] + c[] + d[]\n\ndef main():\n    var x = 1\n    var y = 2\n    var z = 3\n    var w = 4\n    print(f(Pointer(to=x), Pointer(to=y), Pointer(to=z), Pointer(to=w)))\n";
    let checked = checked_source_with_std(source, "alias_origin_binders.mojo").expect("check");
    let statement = checked
        .statements()
        .iter()
        .find(|statement| {
            matches!(&statement.kind, mojito::ast::StmtKind::Def { name, .. } if name == "f")
        })
        .expect("def 'f'");
    let site = mojito::checked::GenericSite::Function {
        module: statement.module.clone(),
        declaration: statement.span,
        syntax: statement.syntax_id,
    };
    let decls = declared_params(&checked, &site);
    let mutability = |wanted: &str| {
        decls
            .iter()
            .find(|decl| decl.name == wanted)
            .and_then(|decl| decl.mutability.clone())
            .unwrap_or_else(|| panic!("'{wanted}' is an origin binder: {decls:?}"))
    };
    assert_eq!(mutability("o1"), Fixed(false));
    assert_eq!(mutability("o2"), Fixed(true));
    assert_eq!(mutability("o3"), Fixed(false));
    let mm = decls.iter().find(|decl| decl.name == "mm").expect("mm");
    assert!(matches!(mm.decl, DeclExtra::Value { .. }));
    assert!(mm.is_mutability);
    assert_eq!(mutability("o4"), Binder(mm.id.clone()));
}

/// A struct's `mut=` binder reads through `Self` as the mutability its
/// governed origin decides, while an origin nothing decides (`Q[_]`) keeps
/// the slot unreadable.
#[test]
fn struct_origin_mutability_binder_reads_through_self() {
    let declaration = "struct Q[mut: Bool, //, origin: Origin[mut=mut]]:
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def g(self) -> Bool:
        return Self.mut

    def k(self) -> Bool:
        comptime m = Self.mut
        return m
";
    check_with_std(&format!(
        "{declaration}
def main():
    var x = 1
    print(Q[origin_of(x)](4).g())
    print(Q[ImmAnyOrigin](4).k())
"
    ))
    .expect("Self.mut reads the origin's mutability");
    let error = check_with_std(&format!(
        "{declaration}
def main():
    print(Q[_].mut)
"
    ))
    .expect_err("an unbound origin decides no mutability");
    assert!(
        error
            .to_string()
            .contains("'mut' refers to an unbound parameter in 'Q[_]'"),
        "{error}"
    );
}

#[test]
fn function_and_method_param_lists_declare_origin_binders_in_place() {
    // A function's and a method's checked lists hold their origin binders
    // in declared order, each after the implicit infer-only `_mlir_origin`
    // binder its type leaves unbound, as a struct's does; a call binds only
    // the argument view, and a function whose only binders are origins is a
    // generator over them that is still a runtime function value.
    let source = "struct S:\n    def __init__(out self):\n        pass\n    def get[o: ImmOrigin, n: Int](self, p: Pointer[Int, o]) -> Int:\n        return p[] + n\n\ndef pick[o: ImmOrigin, n: Int](p: Pointer[Int, o]) -> Int:\n    return p[] + n\n\ndef only[o: ImmOrigin](p: Pointer[Int, o]) -> Int:\n    return p[]\n\ndef main():\n    var x = 1\n    print(pick[n=2](Pointer(to=x)), S().get[n=3](Pointer(to=x)), only(Pointer(to=x)))\n";
    let checked = checked_source_with_std(source, "function_origin_binders.mojo").expect("check");
    let def_of = |wanted: &str| {
        checked
            .statements()
            .iter()
            .find(|statement| {
                matches!(&statement.kind, mojito::ast::StmtKind::Def { name, .. } if name == wanted)
            })
            .unwrap_or_else(|| panic!("def '{wanted}'"))
    };
    let site_of = |wanted: &str| {
        let statement = def_of(wanted);
        mojito::checked::GenericSite::Function {
            module: statement.module.clone(),
            declaration: statement.span,
            syntax: statement.syntax_id,
        }
    };
    let module = checked
        .statements()
        .iter()
        .find_map(|statement| match &statement.kind {
            mojito::ast::StmtKind::Struct { name, .. } if name == "S" => {
                Some(statement.module.clone())
            }
            _ => None,
        })
        .expect("S");
    let method = mojito::checked::GenericSite::Method {
        module,
        declaration: "S".to_string(),
        method: 1,
    };
    for site in [site_of("pick"), method] {
        let decls = declared_params(&checked, &site);
        let [
            raw @ Declared {
                decl: DeclExtra::Origin { .. },
                infer_only: true,
                ..
            },
            o @ Declared {
                decl: DeclExtra::Origin { .. },
                ..
            },
            n @ Declared {
                decl: DeclExtra::Value { .. },
                ..
            },
        ] = decls.as_slice()
        else {
            panic!("_mlir_origin, o, n in declared order: {decls:?}");
        };
        assert_eq!((raw.slot(), o.slot(), n.slot()), (0, 1, 2));
        assert_eq!(argument_names(&decls), ["n"]);
    }
    let types: Vec<_> = ["pick", "only"]
        .into_iter()
        .map(|name| {
            let statement = def_of(name);
            *checked
                .checked()
                .checked_type_at(&mojito::checked::AnnotationSite::FunctionType {
                    module: statement.module.clone(),
                    declaration: statement.span,
                    syntax: statement.syntax_id,
                })
                .unwrap_or_else(|| panic!("'{name}' has a type"))
        })
        .collect();
    let ctx = checked.context();
    let Some(generic) = types[0].generic_func(ctx) else {
        panic!("pick is generic: {}", spelled(ctx, types[0]));
    };
    let params = DeclaredParams::new(ctx, &generic);
    assert!((params.params().first()).is_some_and(DeclaredParam::is_origin));
    assert_eq!(params.argument_view().params().len(), 1);
    assert!(
        types[1].is_runtime_function(ctx),
        "only is a runtime function value: {}",
        spelled(ctx, types[1])
    );
}

#[test]
fn a_ref_contract_names_its_origin_binder_and_a_call_binds_it_to_the_union_it_names() {
    // `pick`'s type names its binder `o` in each `ref [o]` contract, as
    // upstream's does, and the call binds `o` to the union its explicit
    // argument names, as the pin requires when the two arguments lend
    // different places. A bare `Origin` declares its implicit `mut` and
    // `_mlir_origin` binders ahead of `o`, so `o` is the third binder.
    let source = "def pick[o: Origin](ref [o] a: Int, ref [o] b: Int) -> ref [o] Int:\n    return b\n\ndef main():\n    var x = 1\n    var y = 2\n    ref both = pick[origin_of(x, y)](x, y)\n    print(both)\n";
    let program = checked_with_std(source).expect("check a binder-named ref contract");
    let (ctx, checked) = (program.context(), program.checked());
    let declared = |name: &str| {
        own_declaring(checked, name)
            .first()
            .and_then(|node| match node.op {
                mojito::checked::CheckedStmtOp::Def(_) => checked.function_type(node).copied(),
                _ => node.binding_ty,
            })
            .unwrap_or_else(|| panic!("declaration '{name}'"))
    };
    let pick = declared("pick");
    let func = pick
        .callable(ctx)
        .unwrap_or_else(|| panic!("'pick' has type {}", spelled(ctx, pick)));
    let contracts = reference_contracts(ctx, &func);
    assert_eq!(contracts.len(), 3);
    assert!(
        contracts.iter().all(|reference| {
            reference.as_ref().is_some_and(|reference| {
                (reference.origin.decl_ref(ctx)).is_some_and(|o| o.slot == 2)
            })
        }),
        "'pick' has type {}",
        spelled(ctx, pick)
    );
    let both = declared("both");
    let lent = both.dyn_cast::<RefType>(ctx).expect("a reference");
    assert!(
        (lent.origin.union_members(ctx)).is_some_and(|members| members.len() == 2),
        "'both' has type {}",
        spelled(ctx, both)
    );
}

#[test]
fn a_callee_origin_binder_bound_from_an_argument_roots_its_reference_result() {
    // A generic function's and a method's own binder, bound from a pointer
    // argument, make the `ref[o]` result borrow the pointee's storage, not
    // an unsolved binder.
    let source = "struct S:\n    def __init__(out self):\n        pass\n    def read[o: ImmOrigin](self, r: Pointer[Int, o]) -> ref[o] Int:\n        return r[]\n\ndef read[T: ImplicitlyCopyable & Movable, o: ImmOrigin](r: Pointer[T, o]) -> ref[o] T:\n    return r[]\n\ndef main():\n    var x = 222\n    ref generic = read(Pointer(to=x))\n    ref method = S().read(Pointer(to=x))\n    print(generic, method)\n";
    let program = checked_with_std(source).expect("check origin-binder reference results");
    let (ctx, checked) = (program.context(), program.checked());
    for name in ["generic", "method"] {
        let binding = *own_declaring(checked, name)
            .first()
            .unwrap_or_else(|| panic!("binding '{name}'"));
        let binding_ty = binding.binding_ty.expect("a binding's type");
        let lent = binding_ty.dyn_cast::<RefType>(ctx).expect("a reference");
        assert!(
            place_parts(ctx, lent.origin.uncast(ctx)).is_some(),
            "'{name}' has type {}",
            spelled(ctx, binding_ty)
        );
    }
}

#[test]
fn an_interior_tag_binder_takes_the_tag_its_call_binds() {
    // `o._get_owned_interior[name]` names its `StringLiteral` binder: a
    // function's and a method's on a parametric struct, which each call
    // binds to the literal its bracket supplies.
    let source = "from std.os import abort\n\nstruct S[n: Int]:\n    var x: Int\n    def __init__(out self):\n        self.x = Self.n\n    def at[name: StringLiteral](ref self) -> ref[origin_of(self)._get_owned_interior[name]] Int:\n        abort(\"x\")\n\ndef at[name: StringLiteral, o: Origin]() -> ref[o._get_owned_interior[name]] Int:\n    abort(\"x\")\n\ndef main():\n    var l = List[Int]()\n    l.append(1)\n    var s = S[1]()\n    ref function = at[\"tag\", origin_of(l)]()\n    ref method = s.at[\"tag\"]()\n    print(function, method)\n";
    let program = checked_with_std(source).expect("check interior tag binders");
    let (ctx, checked) = (program.context(), program.checked());
    let tag = PayloadSeg::Interior(PayloadTag::Known("tag".to_string()));
    for name in ["function", "method"] {
        let binding = *own_declaring(checked, name)
            .first()
            .unwrap_or_else(|| panic!("binding '{name}'"));
        let binding_ty = binding.binding_ty.expect("a binding's type");
        let lent = binding_ty.dyn_cast::<RefType>(ctx).expect("a reference");
        assert!(
            place_parts(ctx, lent.origin).is_some_and(|(_, path)| path.last() == Some(&tag)),
            "'{name}' has type {}",
            spelled(ctx, binding_ty)
        );
    }
}

#[test]
fn an_interior_tag_left_parametric_is_rejected_where_used() {
    // As at the pin: a call result over a tag the caller leaves parametric,
    // a method's or a function's, and a `ref` parameter declared at one.
    let callee = "from std.os import abort\n\nstruct S:\n    var x: Int\n    def __init__(out self):\n        self.x = 1\n    def at[name: StringLiteral](ref self) -> ref[origin_of(self)._get_owned_interior[name]] Int:\n        abort(\"x\")\n\ndef at[name: StringLiteral, o: Origin](p: Pointer[Int, _]) -> Span[Int, o._get_owned_interior[name]]:\n    abort(\"x\")\n\n";
    for body in [
        "def f[name: StringLiteral](mut l: List[Int]):\n    var s = at[name, origin_of(l)](l.unsafe_ptr())\n    print(len(s))\n",
        "def f[name: StringLiteral](mut s: S):\n    ref r = s.at[name]()\n    print(r)\n",
        "def f[name: StringLiteral, o: Origin](ref[o._get_owned_interior[name]] x: Int) -> Int:\n    abort(\"x\")\n",
    ] {
        let source = format!("{callee}{body}\ndef main():\n    print(1)\n");
        assert_eq!(
            check_with_std(&source),
            Err(TypeError::ParametricInteriorTag),
            "{body}"
        );
    }
}

#[test]
fn origin_projection_members_read_through_the_declaration() {
    // `Origin._get_owned_interior` and `Origin._subtree` are `std.origin`'s
    // declared comptime members, read on an origin binder as at the pin.
    let source = "def f[o: Origin]():\n    comptime r = o._get_owned_interior[\"a\"]\n    comptime s = o._subtree\n    print(\"ok\")\n\ndef main():\n    var x = 1\n    f[origin_of(x)]()\n    print(x)\n";
    assert_eq!(check_with_std(source), Ok(()));
}

#[test]
fn a_reference_at_a_binder_interior_returns_under_its_contract() {
    // `comptime res = base._get_owned_interior[name]` names the body's own
    // binder, a `!lit.ref` at it keeps the interior, and the contract's tag
    // over `name` is the body's, as upstream's
    // `Pointer._get_ref_with_unsafe_interior_origin` body relies on.
    let body = "    comptime res = base._get_owned_interior[name]\n    comptime ref_type = __mlir_type[`!lit.ref<`, Int, `, `, res._mlir_origin, `>`]\n    return __get_litref_as_mvalue(__mlir_op.`lit.ref.from_pointer`[_type=ref_type, name=\"(pointer pointee)\".value](p._mlir_value))\n";
    let source = format!(
        "def f[name: StringLiteral, base: Origin](p: Pointer[Int, _]) -> ref[base._get_owned_interior[name]] Int:\n{body}\ndef main():\n    var l: List[Int] = [1]\n    ref r = f[\"element\", origin_of(l)](l.unsafe_ptr())\n    print(r)\n"
    );
    assert_eq!(check_with_std(&source), Ok(()));
    // The whole base is not the interior the contract declares.
    let whole = source.replace(
        "comptime res = base._get_owned_interior[name]",
        "comptime res = base",
    );
    assert_eq!(
        check_with_std(&whole),
        Err(TypeError::ReturnOriginIncompatible)
    );
}

#[test]
fn an_origin_argument_applying_an_origin_valued_alias_binds_its_operand() {
    // The application binds the alias binder's implicit `_mlir_origin` from
    // its operand, so its value's type names the operand's projected
    // origin, as at the pin, through an alias or a struct member.
    for declaration in [
        "comptime Elem[origin: Origin] = origin._get_owned_interior[\"element\"]\n\ndef first(ref l: List[Int]) -> Span[Int, Elem[origin_of(l)]]:\n",
        "struct H:\n    comptime Elem[origin: Origin] = origin._get_owned_interior[\"element\"]\n    var x: Int\n\ndef first(ref l: List[Int]) -> Span[Int, H.Elem[origin_of(l)]]:\n",
        "comptime Elem[origin: Origin] = origin._get_owned_interior[\"element\"]\n\ndef first(l: List[Int]) -> Span[Int, Elem[origin_of(l)]]:\n",
    ] {
        let source = format!(
            "{declaration}    return l[0:len(l)]\n\ndef main():\n    var l: List[Int] = [1]\n    print(first(l)[0])\n"
        );
        assert_eq!(check_with_std(&source), Ok(()), "{declaration}");
    }
    // The whole list is not the interior the alias projects.
    let whole = "comptime Elem[origin: Origin] = origin._get_owned_interior[\"element\"]\n\ndef first(ref l: List[Int]) -> ref[Elem[origin_of(l)]] List[Int]:\n    return l\n\ndef main():\n    var l: List[Int] = [1]\n    print(len(first(l)))\n";
    assert_eq!(
        check_with_std(whole),
        Err(TypeError::ReturnOriginIncompatible)
    );
}

#[test]
fn an_inherited_default_with_an_alias_typed_origin_binder_is_unsupported() {
    // The default's registered signature classifies `o: Imm` as an origin
    // binder, which no conformer's wrapper forwards yet (R571).
    let source = "comptime Imm = ImmOrigin\n\ntrait T:\n    def get(self) -> Int: ...\n\n    def read[o: Imm](self, p: Pointer[Int, o]) -> Int:\n        return p[] + self.get()\n\n\nstruct A(T):\n    var v: Int\n\n    def __init__(out self, v: Int):\n        self.v = v\n\n    def get(self) -> Int:\n        return self.v\n";
    match check_with_std(source) {
        Err(TypeError::Unsupported(reason)) => assert!(reason.contains("names an origin")),
        other => panic!("expected an unsupported default, got {other:?}"),
    }
}

#[test]
fn a_struct_header_default_reads_a_later_structs_comptime_member() {
    let declarations = "
struct K(ImplicitlyCopyable, TrivialRegisterPassable):
    var v: Int
    comptime ONE = K(1)
    def __init__(out self, v: Int):
        self.v = v
";
    for header in ["K = K.ONE", "K = .ONE"] {
        ok_std(&format!(
            "struct Q[n: {header}]:
    def __init__(out self):
        pass
    def get(self) -> Int:
        return Self.n.v
{declarations}
def main():
    print(Q().get())
"
        ));
    }
    let error = err_std(&format!(
        "struct Q[n: K = K.NOPE]:
    def __init__(out self):
        pass
{declarations}
def main():
    _ = Q()
"
    ));
    assert!(
        error.to_string().contains("has no attribute 'NOPE'"),
        "{error}"
    );
}

#[test]
fn a_comptime_alias_binds_its_origin_arguments() {
    ok_std(
        "
comptime MP[T: AnyType, origin: MutOrigin] = Pointer[T, origin]
def f(p: MP[Int, _]) -> Int:
    p[] = 9
    return p[]
def g[o: MutOrigin](p: MP[Int, o]) -> Int:
    return p[]
def main():
    var x = 5
    var q: MP[Int, origin_of(x)] = Pointer(to=x)
    print(q[], f(q), g(q))
",
    );
    ok_std(
        "
struct S[o: MutOrigin](ImplicitlyCopyable):
    var p: Pointer[Int, Self.o]
    def __init__(out self, p: Pointer[Int, Self.o]):
        self.p = p
comptime AS[o: MutOrigin] = S[o]
def g(s: AS[_]) -> Int:
    return s.p[]
def main():
    var x = 5
    print(g(S(Pointer(to=x))))
",
    );
    let error = err_std(
        "
comptime MP[T: AnyType, origin: MutOrigin] = Pointer[T, origin]
def main():
    var x = 5
    var q: MP[Int, ImmOrigin(origin_of(x))] = Pointer(to=x)
    print(q[])
",
    );
    assert!(
        error.to_string().contains(
            "value passed to 'origin' cannot be converted from 'ImmOrigin' to 'MutOrigin'"
        ),
        "{error}"
    );
}

#[test]
fn a_ref_origin_result_takes_the_receiver_instances_mut() {
    // `ref[Self.o]` over `o: Origin[mut=m]` has `m`'s mutability, so a read
    // method of a holder whose origin is mutable mutates through it. Each
    // holder binds `o` from one argument, as the pin requires.
    ok_std(
        "
struct Acc(Movable):
    var n: Int
    def __init__(out self):
        self.n = 0
    def bump(mut self, k: Int):
        self.n += k
struct MyPtr[mut: Bool, //, T: AnyType, o: Origin[mut=mut]](ImplicitlyCopyable):
    var p: Pointer[Self.T, Self.o]
    def __init__(out self, p: Pointer[Self.T, Self.o]):
        self.p = p
    def get(self) -> ref[Self.o] Self.T:
        return self.p[]
struct HolderP[o: Origin[mut=True]]:
    var p: MyPtr[Acc, Self.o]
    def __init__(out self, p: MyPtr[Acc, Self.o]):
        self.p = p
    def go(self):
        self.p.get().bump(3)
struct HolderQ[o: Origin[mut=True]]:
    var q: Pointer[Acc, Self.o]
    def __init__(out self, q: Pointer[Acc, Self.o]):
        self.q = q
    def go(self):
        self.q.__getitem__().bump(3)
def main():
    var a = Acc()
    var b = Acc()
    HolderP(MyPtr(Pointer(to=a))).go()
    HolderQ(Pointer(to=b)).go()
",
    );
    // An `ImmOrigin` instance argument makes the same result immutable,
    // whatever origin it resolves to.
    for store in [
        "var q: Pointer[Int, ImmOrigin(origin_of(x))] = Pointer(to=x)\n    q.__getitem__() = 5",
        "var q = MyPtr[Int, ImmOrigin(origin_of(x))](Pointer(to=x))\n    q.get() = 5",
    ] {
        let error = err_std(&format!(
            "
struct MyPtr[mut: Bool, //, T: AnyType, o: Origin[mut=mut]](ImplicitlyCopyable):
    var p: Pointer[Self.T, Self.o]
    def __init__(out self, p: Pointer[Self.T, Self.o]):
        self.p = p
    def get(self) -> ref[Self.o] Self.T:
        return self.p[]
def main():
    var x = 3
    {store}
"
        ));
        assert!(
            error
                .to_string()
                .contains("immutable reference returned by method call"),
            "{error}"
        );
    }
}

#[test]
fn a_structs_associated_type_binds_its_origin_binders() {
    ok_std(
        "
struct S[mut: Bool, //, o: Origin[mut=mut]]:
    comptime R = Pointer[Int, Self.o]
def main():
    var x = 5
    var r: S[origin_of(x)].R = Pointer(to=x)
    print(r[])
",
    );
}

#[test]
fn a_structs_type_and_origin_parameters_read_through_a_value() {
    let header = "
struct S[mut: Bool, //, T: AnyType, origin: Origin[mut=mut], *, k: Int = 1](ImplicitlyCopyable):
    var a: Int
    def __init__(out self):
        self.a = 0
";
    ok_std(&format!(
        "{header}
def f(other: S) -> S[other.T, ImmOrigin(other.origin), k=other.k]:
    return S[other.T, ImmOrigin(other.origin), k=other.k]()
def main():
    var x = 5
    var s = S[Int, origin_of(x)]()
    var o = s.origin
    comptime T = type_of(s).T
    var y: T = 3
    var z: s.T = 4
    print(s.mut, s.k, y, z, f(s).a)
"
    ));
    let error = err_std(&format!(
        "{header}
def main():
    var x = 5
    var s = S[Int, origin_of(x)]()
    print(s.nope)
"
    ));
    assert!(error.to_string().contains("has no field 'nope'"), "{error}");
    let error = err_std(&format!(
        "{header}
def f(other: S) -> S[other.U, ImmOrigin(other.origin)]:
    return S[other.U, ImmOrigin(other.origin)]()
def main():
    var x = 5
    print(f(S[Int, origin_of(x)]()).a)
"
    ));
    assert!(error.to_string().contains("no attribute 'U'"), "{error}");
    err_std(&format!(
        "{header}
def main():
    var x = 5
    var s = S[Int, origin_of(x)]()
    print(s.T)
"
    ));
}

#[test]
fn a_pointers_parameters_read_through_its_declaration() {
    ok_std(
        "
def main():
    var x = 5
    var p = Pointer(to=x)
    var o = p.origin
    comptime T = type_of(p).T
    var y: T = 3
    var z: p.T = 4
    print(p.address_space, p.mut, y, z, conforms_to(type_of(p), Writable))
",
    );
}

#[test]
fn a_construction_infers_a_parent_structs_origin_only_from_its_arguments() {
    let header = "
struct V[mut: Bool, //, origin: Origin[mut=mut]]:
    var k: Int
    def __init__(out self, k: Int):
        self.k = k
";
    ok_std(&format!(
        "{header}
def main():
    var l = 3
    print(V[origin_of(l)](5).k)
"
    ));
    for construction in ["V(5)", "V[_](5)"] {
        let error = err_std(&format!(
            "{header}
def main():
    var l = 3
    var v: V[origin_of(l)] = {construction}
    print(v.k)
"
        ));
        assert!(
            error
                .to_string()
                .contains("failed to infer parameter 'mut' of parent struct 'V'"),
            "{error}"
        );
    }
}

#[test]
fn an_alias_of_an_existential_parameter_type_names_that_parameter() {
    // `type_of(writer)` over `mut writer: Some[Writer]` is the method's own
    // writer type, as at the pin: a nested `def` taking it is the callable a
    // parameter over that type expects, in a struct's method and in a
    // trait's default alike.
    let apply = "def apply[W: Writer, //, f: def[T: Writable](field: T, mut writer: W) thin](x: Int, mut writer: W):\n    f(x, writer)\n\n";
    let body = "        comptime WriterType = type_of(writer)\n\n        def inner[T: Writable](field: T, mut writer: WriterType):\n            field.write_to(writer)\n\n        apply[f=inner](1, writer)\n";
    ok_std(&format!(
        "{apply}struct S:\n    def show(self, mut writer: Some[Writer]):\n{body}"
    ));
    ok_std(&format!(
        "{apply}trait Show:\n    def show(self, mut writer: Some[Writer]):\n{body}\nstruct S(Show):\n    pass\n"
    ));
}

#[test]
fn an_annotation_expression_is_evaluated_in_the_type_context() {
    check_with_std(
        "def g(x: Int if True else Int) -> Int if True else Int:\n    var y: Int if True else Int = x\n    return y\n\ndef f[n: Int if True else Int]() -> Int:\n    return n\n",
    )
    .expect("a conditional of types is a type");
    for (annotation, message) in [
        ("3", "expected a type, found a value"),
        ("def() -> Int == Int", "expected a type, found a value"),
        (
            "def(Int) -> Int & Copyable",
            "'AnyStruct[Int]' does not implement the '__and__' method",
        ),
        (
            "Int & Copyable",
            "'AnyStruct[Int]' does not implement the '__and__' method",
        ),
        (
            "Copyable & Movable | Copyable",
            "'AnyTrait[Copyable]' does not implement the '__or__' method",
        ),
        ("M.f()", "Undefined variable 'M'"),
        ("Pair[Int](1)(2)", "Undefined variable 'Pair'"),
        ("type_of(a, b)", "'type_of' expects 1 argument(s), got 2"),
    ] {
        let source = format!("def f(x: {annotation}):\n    pass\n");
        let error = check_with_std(&source).expect_err(annotation);
        assert!(error.to_string().contains(message), "{annotation}: {error}");
    }
    let error = check_with_std("struct S:\n    def f(self) -> Self.make():\n        pass\n")
        .expect_err("a method call is no type");
    assert!(
        error
            .to_string()
            .contains("'S' value has no attribute 'make'"),
        "{error}"
    );
}

#[test]
fn syntax_typed_only_to_evaluate_it_leaves_no_record_for_the_handoff() {
    // An origin alias's `Origin(...)` construction, a parameter-position
    // `==`'s dunder call, and a concluding `comptime match` case's
    // condition are typed only to evaluate them: the evaluation erases
    // their records, so nothing is pending at the handoff, which asserts
    // it.
    let source = "\
struct S[o: Origin]:
    def __init__(out self):
        pass


def enabled[mode: StaticString]() -> Bool:
    comptime if mode == \"none\" or mode == \"safe\":
        return False
    else:
        return True


def pick[b: Bool]() -> Int:
    comptime match b:
        case True:
            return 1
        case False:
            return 0


def main():
    var s = S[MutAnyOrigin]()
    _ = s^
    print(enabled[\"safe\"](), pick[True]())
";
    check_with_std(source).expect("the program checks");
}

// --- `guard` ---

#[test]
fn guard_bindings_reach_the_continuation_and_else_may_leave_any_way() {
    ok_std(
        "from std.os import abort\n\
         def f(p: Tuple[Int, Int]) -> Int:\n    guard case (0, v) = p else:\n        return -1\n    return v\n\
         def g(n: Int) raises -> Int:\n    guard n > 0 else:\n        raise \"no\"\n    return n\n\
         def h(n: Int) -> Int:\n    guard n > 0 else:\n        abort(\"no\")\n    return n\n\
         def k(n: Int) -> Int:\n    guard n > 0 else:\n        while True:\n            pass\n    return n\n\
         def loops() -> Int:\n    var total = 0\n    for i in range(6):\n        guard i % 2 == 0 else:\n            continue\n        guard i < 5 else:\n            break\n        total += i\n    return total\n",
    );
}

#[test]
fn guard_else_must_not_fall_through() {
    let message = "guard 'else' block must not fall through";
    assert_eq!(
        err_std("def f(x: Int) -> Int:\n    guard case 0 = x else:\n        pass\n    return x\n"),
        TypeError::FallthroughError(message.into())
    );
    assert_eq!(
        err_std(
            "def f[n: Int]() -> Int:\n    comptime guard n > 0 else:\n        pass\n    return n\n"
        ),
        TypeError::FallthroughError(message.into())
    );
}

#[test]
fn guard_bindings_belong_to_the_enclosing_scope_but_not_the_else() {
    assert_eq!(
        err_std(
            "def f(p: Tuple[Int, Int]) -> Int:\n    var v = 5\n    guard case (0, v) = p else:\n        return -1\n    return v\n"
        ),
        TypeError::Redeclaration("v".into())
    );
    assert_eq!(
        err_std(
            "def f(p: Tuple[Int, Int]) -> Int:\n    guard case (0, v) = p else:\n        return -1\n    var v = 3\n    return v\n"
        ),
        TypeError::Redeclaration("v".into())
    );
    assert_eq!(
        err_std(
            "def f(p: Tuple[Int, Int]) -> Int:\n    guard case (0, v) = p else:\n        return v\n    return v\n"
        ),
        TypeError::UndefinedVariable("v".into())
    );
    assert_eq!(
        err_std("def f(c: Bool) -> Int:\n    guard c else:\n        return 0\n"),
        TypeError::MissingReturn("f".into())
    );
}

// --- The order a case's pattern, guard, and body are checked in ---

/// Asserts that the first error of a program is the undefined name `missing`.
#[track_caller]
fn assert_first_missing(source: &str, missing: &str) {
    assert_eq!(
        err_std(source),
        TypeError::UndefinedVariable(missing.into()),
        "{source}"
    );
}

#[test]
fn every_pattern_of_a_match_is_read_before_the_first_body() {
    let error = err_std(
        "def f(n: Int) -> Int:\n    match n:\n        case 1:\n            return missing_body\n        case (var x, var y):\n            return 2\n        case _:\n            return 3\n",
    );
    assert_eq!(
        error.to_string(),
        "expected a tuple type to match against, got 'Int'"
    );
}

#[test]
fn a_cluster_checks_its_bodies_in_key_order() {
    assert_first_missing(
        "def f(n: Int) -> Int:\n    match n:\n        case 2:\n            return missing_two\n        case 1:\n            return missing_one\n        case _:\n            return 3\n",
        "missing_one",
    );
}

#[test]
fn a_case_is_tested_and_bound_after_the_bodies_before_it() {
    assert_first_missing(
        "def f(n: Int) -> Int:\n    match n:\n        case 1 if missing_guard:\n            return 1\n        case == missing_value:\n            return 2\n        case _:\n            return 3\n",
        "missing_guard",
    );
    assert_first_missing(
        "def f(n: Int) -> Int:\n    match n:\n        case 5:\n            return missing_five\n        case == missing_value:\n            return 2\n        case 1:\n            return 1\n        case _:\n            return 0\n",
        "missing_five",
    );
    assert_first_missing(
        "struct S(Movable):\n    var v: Int\n\n    def __init__(out self, v: Int):\n        self.v = v\n\ndef f(s: S) -> Int:\n    match s:\n        case S(v=3):\n            return missing_body\n        case var t:\n            return t.v\n",
        "missing_body",
    );
    assert_first_missing(
        "def f(t: Tuple[Int, Int]) -> Int:\n    match t:\n        case (3, _):\n            return missing_body\n        case (1, var a) | (var b, 2):\n            return 1\n        case _:\n            return 2\n",
        "missing_body",
    );
}

#[test]
fn every_comptime_condition_is_read_before_the_first_arm() {
    assert_first_missing(
        "def f[n: Int]() -> Int:\n    comptime if n == 1:\n        return missing_one\n    elif missing_condition:\n        return 2\n    else:\n        return 3\n",
        "missing_condition",
    );
    assert_first_missing(
        "def f[n: Int]() -> Int:\n    comptime match n:\n        case 1:\n            return missing_one\n        case == missing_value:\n            return 2\n        case _:\n            return 3\n",
        "missing_value",
    );
}

#[test]
fn a_comptime_match_checks_its_concluding_case_last() {
    assert_first_missing(
        "def f[n: Int]():\n    comptime match n:\n        case _:\n            print(missing_any)\n        case 1:\n            print(missing_one)\n",
        "missing_one",
    );
}

#[test]
fn a_guard_reads_its_pattern_then_its_else_then_binds() {
    let error = err_std(
        "def f(n: Int) -> Int:\n    guard case (var a, var b) = n else:\n        return missing_else\n    return a\n",
    );
    assert_eq!(
        error.to_string(),
        "expected a tuple type to match against, got 'Int'"
    );
    assert_first_missing(
        "def f(t: Tuple[Int, Int]) -> Int:\n    var a = 5\n    guard case (1, var a) = t else:\n        return missing_else\n    return a\n",
        "missing_else",
    );
}

#[test]
fn an_if_case_body_is_a_scope_inside_its_bindings() {
    ok_std(
        "def f(t: Tuple[Int, Int]):\n    if case (1, var a) = t:\n        var a = \"body\"\n        print(a)\n",
    );
    assert_eq!(
        err_std(
            "def f(t: Tuple[Int, Int]):\n    while case (1, var a) = t:\n        var a = \"body\"\n        print(a)\n"
        ),
        TypeError::Redeclaration("a".into())
    );
}
