use mojito::Ty;
use mojito::checked::{CheckedOp, CheckedStmtOp, ImplicitOp, WalkResult, Walked};
use mojito::{Compiler, CompilerError, ValueCategory};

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

#[test]
fn compiler_driver_runs_the_authoritative_pipeline() {
    let compiler = Compiler::default();
    let program = compiler
        .compile_unlinked("comptime n = 2 + 3\ndef main():\n    var x: Int = n\n    print(x)\n")
        .expect("compile");
    let execution = compiler.execute(&program).expect("execute");
    assert_eq!(execution.output, "5\n");
    // A module constant is a parameter expression, not a module binding:
    // its read in `main` is the parameter constant the check bound.
    assert!(program.checked().expressions().iter().any(|expression| {
        matches!(&expression.op, CheckedOp::ParamConstant { value, .. } if value.to_string() == "5")
    }));
}

#[test]
fn compiler_materializes_only_closed_public_tuple_signatures() {
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "from std.math import DivModable\n\ndef quotient_rem[T: DivModable](a: T, b: T) -> Tuple[T, T]:\n    return divmod(a, b)\n\ndef main():\n    var first: Tuple[Int, Int] = quotient_rem(7, 2)\n    var second: Tuple[Int, Int] = quotient_rem(-7, 2)\n    print(first[0], first[1])\n    print(second[0], second[1])\n",
            std::path::Path::new("/tmp/mojito_divmod_tuples.mojo"),
        )
        .expect("a generic Tuple signature waits for concrete call-site substitution");
    let execution = compiler.execute(&program).expect("execute divmod tuples");
    assert_eq!(execution.output, "3 1\n-4 1\n");
}

#[test]
fn compile_time_defines_reach_the_check_and_the_elaborator() {
    let source = "from std.sys import get_defined_dtype, get_defined_int, is_defined\n\n\
                  def main():\n    \
                  comptime n = get_defined_int[\"N\", 7]()\n    \
                  print(n, is_defined[\"FLAG\"](), get_defined_dtype[\"DT\", DType.int8]())\n";
    let path = std::path::Path::new("/tmp/mojito_defines.mojo");
    let run = |compiler: Compiler| {
        let program = compiler.compile_source(source, path)?;
        compiler.execute(&program).map(|execution| execution.output)
    };
    assert_eq!(
        run(Compiler::default()).expect("no defines"),
        "7 False int8\n"
    );
    assert_eq!(
        run(Compiler::default().with_defines([("N", "42"), ("FLAG", ""), ("DT", "float32")]))
            .expect("defines"),
        "42 True float32\n"
    );
    let error = run(Compiler::default().with_defines([("DT", "bogus")]))
        .expect_err("an invalid DType define fails its instance");
    assert!(
        error.to_string().contains("invalid DType define for 'DT'"),
        "{error}"
    );
}

#[test]
fn compiler_driver_reports_the_failing_stage() {
    let compiler = Compiler::default();
    let error = compiler
        .compile_unlinked("def bad() -> Int:\n    return missing\n")
        .expect_err("type error");
    assert!(matches!(error, CompilerError::Type(_)));

    let error = compiler
        .compile_unlinked(
            "@fieldwise_init\nstruct P:\n    var x: Int\ndef main():\n    var p: P = P(1)\n    var q: P = p^\n    print(p.x)\n",
        )
        .expect_err("ownership error");
    assert!(matches!(error, CompilerError::Ownership(_)));
}

#[test]
fn float_literal_into_an_integer_lane_fails_its_assert() {
    // Upstream's `@implicit SIMD.__init__(FloatLiteral)` outranks the
    // `Intable` overload and converts a literal implicitly, and its
    // instance asserts a float dtype.
    for source in [
        "def main():\n    var i = Int(3.9)\n    print(i)\n",
        "def main():\n    var u = UInt(3.0)\n    print(u)\n",
        "def main():\n    var b = Byte(1.5)\n    print(b)\n",
        "def main():\n    var x: Int = 2.5\n    print(x)\n",
        "def main():\n    var v = SIMD[DType.int32, 2](1.5, 2.5)\n    print(v)\n",
    ] {
        let compiler = Compiler::default();
        let program = compiler
            .compile_source(source, std::path::Path::new("float_literal.mojo"))
            .expect("the check accepts the construction");
        let error = program
            .concrete_mir()
            .expect_err("the instance's assert fails")
            .to_string();
        assert!(
            error.contains("constraint failed: the SIMD type must be floating point"),
            "{source}: {error}"
        );
    }
}

#[test]
fn compiler_rejects_executable_file_scope() {
    let compiler = Compiler::default();
    let error = compiler
        .compile_unlinked("var x: Int = 1\nprint(x)\n")
        .expect_err("file-scope execution must be rejected");
    assert!(matches!(
        error,
        CompilerError::Type(mojito::TypeError::InvalidModuleScope(_))
    ));
}

#[test]
fn checked_boundary_carries_types_categories_and_edges() {
    let program = Compiler::default()
        .compile_unlinked(
            "def choose(value: Int) -> Int:\n    return value\ndef choose(value: String) -> Int:\n    return value.byte_length()\ndef main():\n    var result: Int = choose(42)\n    print(result)\n",
        )
        .expect("compile");
    let expressions = program.checked().expressions();
    assert!(
        expressions
            .iter()
            .all(|node| node.id.0 < expressions.len() as u32)
    );
    assert!(
        expressions.iter().all(|node| {
            node.ty.is_some()
                || matches!(
                    node.category,
                    ValueCategory::Type | ValueCategory::CompileTime
                )
        }),
        "runtime checked expressions must carry types: {expressions:#?}"
    );
    assert!(expressions.iter().any(|node| {
        node.ty.as_ref().is_some_and(|ty| ty.to_string() == "Int")
            && node.category == ValueCategory::Place
    }));
    assert!(expressions.iter().any(|node| {
        node.op
            .callee()
            .is_some_and(|callee| callee.target.is_some())
    }));
    assert!(
        expressions
            .iter()
            .flat_map(|node| node.op.operands())
            .all(|child| (child.0 as usize) < expressions.len())
    );
}

#[test]
fn checked_hir_and_mir_retain_selected_trait_call_effects() {
    let program = Compiler::default()
        .compile_unlinked(
            "trait Fallible:\n    def run(self) raises -> Int: ...\n\n@fieldwise_init\nstruct Failure(Fallible):\n    var code: Int\n    def run(self) raises -> Int:\n        raise \"failed\"\n        return self.code\n\ndef invoke[T: Fallible](value: T) raises -> Int:\n    return value.run()\n\ndef main():\n    try:\n        var ignored = invoke(Failure(1))\n    except error:\n        pass\n",
        )
        .expect("compile trait effect program");

    let checked_call = program.checked().expressions().iter().find(|expression| {
        matches!(
            &expression.op,
            mojito::checked::CheckedOp::MethodCall { method, .. } if method == "run"
        )
    });
    assert_eq!(
        checked_call
            .and_then(|expression| expression.effects.raises.as_ref())
            .map(ToString::to_string),
        Some("Error".to_string())
    );

    let mir = mojito::mir::lower_checked_program(program.checked());
    assert!(mir.functions.iter().any(|(_, function)| {
        mojito::mir::nested_instructions(&function.body)
            .into_iter()
            .any(|instruction| {
                matches!(
                    instruction,
                    mojito::mir::MirInstr::MethodCall {
                        method,
                        raises: Some(raises),
                        ..
                    } if method == "run" && raises.ty.to_string() == "Error"
                )
            })
    }));
}

#[test]
fn generic_struct_methods_are_instantiated_per_instance() {
    // A generic struct's method holding a `comptime if` on `Self.T` is
    // checked once as a template: calls on every instance name it, MIR keeps
    // it alone, and the elaborator instantiates it per instance, folding the
    // branch there. `_unqualified_type_name[Self]` is spelled per instance
    // the same way.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "from std.reflection.type_info import _unqualified_type_name\n\nstruct Box[T: Copyable & Deinitable](Copyable, Movable):\n    var value: Self.T\n\n    @no_inline\n    def __init__(out self, var value: Self.T):\n        self.value = value^\n\n    @no_inline\n    def type_name(self) -> String:\n        return String(_unqualified_type_name[Self]())\n\n    @no_inline\n    def kind(self) -> String:\n        comptime if Self.T == Int:\n            return String(\"int box\")\n        else:\n            return String(\"other box\")\n\ndef main():\n    var a = Box[Int](7)\n    var b = Box(String(\"seven\"))\n    print(a.type_name(), b.type_name())\n    print(a.kind(), b.kind())\n",
            std::path::Path::new("/tmp/mojito_generic_struct_instances.mojo"),
        )
        .expect("compile the generic struct");
    let targets = resolved_callables(program.checked());
    assert!(
        targets
            .values()
            .filter(|target| target.starts_with("Box.kind"))
            .all(|target| target == "Box.kind"),
        "every instance's call names the template: {targets:?}"
    );
    let parametric: Vec<&String> = program
        .mir()
        .functions
        .iter()
        .map(|(name, _)| name)
        .collect();
    for template in ["Box.kind", "Box.type_name"] {
        assert_eq!(
            parametric
                .iter()
                .filter(|name| name.starts_with(template))
                .count(),
            1,
            "MIR keeps the one template {template}: {parametric:?}"
        );
    }
    let concrete = program.concrete_mir().expect("elaborate");
    // An instance that never reads `self` drops it (`kind$REMOVED$ARG`).
    let instances: std::collections::BTreeSet<&str> = concrete
        .program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| {
            name.strip_prefix("Box$mono$")
                .and_then(|instance| instance.rsplit_once('.'))
                .is_some_and(|(_, member)| member.split('$').next() == Some("kind"))
        })
        .collect();
    assert_eq!(
        instances.len(),
        2,
        "one instance per struct instance: {instances:?}"
    );
    let output = compiler.execute(&program).expect("run the instances");
    assert_eq!(
        output.output,
        "Box[SIMD[DType.int, 1]] Box[String]\nint box other box\n"
    );
}

#[test]
fn overloaded_constructor_family_is_instantiated_as_one_overload_set() {
    // A generic struct's overloaded constructors, one of which declares a
    // nested `def`, are templates the checker selects by their own `$ov$`
    // names; the elaborator instantiates each selected member for the
    // instance, and the nested `def` it lifts is no constructor.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "struct Box[T: Copyable & Deinitable](Copyable, Movable):\n    var value: Self.T\n\n    @no_inline\n    def __init__(out self, var value: Self.T):\n        self.value = value^\n\n    @no_inline\n    def __init__(out self, var value: Self.T, twice: Bool):\n        @no_inline\n        def same(flag: Bool) -> Bool:\n            return flag\n        var kept = same(twice)\n        self.value = value^\n\n    @no_inline\n    def kind(self) -> String:\n        comptime if Self.T == Int:\n            return String(\"int\")\n        else:\n            return String(\"other\")\n\ndef main():\n    var a = Box[Int](7)\n    var b = Box[Int](8, True)\n    print(a.kind(), b.kind())\n",
            std::path::Path::new("/tmp/mojito_constructor_family_clones.mojo"),
        )
        .expect("compile the constructor family");
    // The nested `def` lifts beside the member that declares it.
    let family = |name: &str| name.starts_with("Box.__init__$ov$") && !name.ends_with("$same");
    let targets = resolved_callables(program.checked());
    let selected: std::collections::BTreeSet<&str> = targets
        .values()
        .map(String::as_str)
        .filter(|target| family(target))
        .collect();
    assert_eq!(
        selected.len(),
        2,
        "each construction names its own member: {targets:?}"
    );
    let concrete = program.concrete_mir().expect("elaborate");
    let names: Vec<&str> = concrete
        .program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    for target in selected {
        let member = target.strip_prefix("Box.").expect("a Box member");
        assert!(
            names.contains(&format!("Box$mono$TInt.{member}").as_str()),
            "the selected member '{target}' is instantiated: {names:?}"
        );
    }
    let output = compiler
        .execute(&program)
        .expect("run the constructor family");
    assert_eq!(output.output, "int int\n");
}

#[test]
fn callable_struct_call_member_is_instantiated_only_where_called() {
    // A struct's `__call__` joins the concrete program only from a call that
    // reaches it, as upstream instantiates only what a call names. It is
    // `@no_inline`, so the call that reaches it stays a call rather than
    // inlining its body.
    let compiler = Compiler::default();
    let concrete_names = |body: &str| {
        let program = compiler
            .compile_source(
                &format!(
                    "@fieldwise_init\nstruct Scale(def(Int) -> Int, ImplicitlyCopyable):\n    var factor: Int\n\n    @no_inline\n    def __call__(self, value: Int) -> Int:\n        return value * self.factor\n\ndef main():\n    var scale = Scale(3)\n{body}"
                ),
                std::path::Path::new("/tmp/mojito_callable_struct_demand.mojo"),
            )
            .expect("compile the callable struct");
        let concrete = program.concrete_mir().expect("elaborate");
        concrete
            .program
            .functions
            .iter()
            .map(|(name, _)| name.clone())
            .filter(|name| name.starts_with("Scale.") && name.contains("__call__"))
            .collect::<Vec<_>>()
    };
    let uncalled = concrete_names("    print(scale.factor)\n");
    assert!(
        uncalled.is_empty(),
        "no call reaches `__call__`: {uncalled:?}"
    );
    let called = concrete_names("    print(scale(14))\n");
    assert_eq!(called, ["Scale.__call__"], "the call reaches `__call__`");
}

#[test]
fn instance_members_are_instantiated_from_their_templates() {
    // On a closed generic-struct instance, every member — one holding a
    // compile-time construct reached by `len(x)`, the `==` dunder, `repr(x)`
    // over a type name, `List[Int]` subscript assignment, the `for` loop's
    // `__iter__` — is a template MIR keeps once, which the elaborator
    // instantiates for the instance.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "from std.reflection.type_info import _unqualified_type_name\n\nstruct Box[T: Copyable & Deinitable](Copyable, Equatable where conforms_to(T, Equatable), Movable, Sized, Writable where conforms_to(T, Writable)):\n    var value: Self.T\n\n    @no_inline\n    def __init__(out self, var value: Self.T):\n        self.value = value^\n\n    @no_inline\n    def __eq__(self, other: Self) -> Bool where conforms_to(Self.T, Equatable):\n        return self.value == other.value\n\n    @no_inline\n    def __len__(self) -> Int:\n        comptime if Self.T == Int:\n            return 1\n        else:\n            return 2\n\n    @no_inline\n    def write_repr_to(self, mut writer: Some[Writer]) where conforms_to(Self.T, Writable):\n        writer.write(_unqualified_type_name[Self](), \"(\", repr(self.value), \")\")\n\ndef main():\n    var a = Box[Int](7)\n    print(a == Box[Int](7), len(a), repr(a))\n    var xs: List[Int] = [1, 2]\n    xs[0] = 5\n    var total = 0\n    for x in xs:\n        total += x\n    print(total)\n",
            std::path::Path::new("/tmp/mojito_instance_clone_dispatch.mojo"),
        )
        .expect("compile the instance dispatch program");
    let parametric: Vec<&String> = program
        .mir()
        .functions
        .iter()
        .map(|(name, _)| name)
        .collect();
    // `write_repr_to` is overloaded with the stub of `Writable`'s default
    // it provides, so its symbol spells its signature.
    for template in ["Box.__len__", "Box.__eq__", "Box.write_repr_to"] {
        assert!(
            parametric.iter().any(|name| {
                name.strip_prefix(template)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(mojito::symbol::OV_SEP))
            }),
            "MIR keeps the template {template}: {parametric:?}"
        );
    }
    assert!(
        parametric.iter().all(|name| !name.contains("$y")),
        "no member is cloned above MIR: {parametric:?}"
    );
    let concrete = program.concrete_mir().expect("elaborate");
    // An instance that removed an unread argument is the member's reduced
    // generator (`Box$mono$TInt.__len__$REMOVED$ARG`).
    for instance in ["Box$mono$TInt.__len__", "Box$mono$TInt.__eq__"] {
        assert!(
            concrete.program.functions.iter().any(|(name, _)| {
                name == instance || name.strip_prefix(instance) == Some("$REMOVED$ARG")
            }),
            "the elaborator instantiates {instance}"
        );
    }
    let output = compiler
        .execute(&program)
        .expect("run the instance dispatch program");
    assert_eq!(output.output, "True 1 Box[SIMD[DType.int, 1]](Int(7))\n7\n");
}

#[test]
fn linked_std_utils_variant_constructs_tests_projects_and_sets() {
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "from std.utils import Variant\n\ndef main():\n    var numeric = Variant[Int, UInt](1)\n    print(numeric.isa[Int](), numeric.isa[UInt]())\n    var value: Variant[Int, String] = Variant[Int, String](7)\n    print(value.isa[Int]())\n    print(value[Int])\n    value.set[String](\"mojo\")\n    print(value.isa[String]())\n    print(value[String])\n",
            std::path::Path::new("/tmp/mojito_variant_completion.mojo"),
        )
        .expect("compile linked Variant");
    let execution = compiler.execute(&program).expect("execute Variant");
    assert_eq!(execution.output, "True False\nTrue\n7\nTrue\nmojo\n");
    // The template serves every instance: its storage operations select
    // `_get_type_index[T, *Ts]()`, which each instance closes. `Variant`'s
    // bodies are the imported package's, and `set` is upstream's
    // `self = Self(value^)`, whose construction selects the alternative.
    let instructions: Vec<&mojito::mir::MirInstr> = program
        .drop_elaborated_mir()
        .functions
        .iter()
        .flat_map(|(_, function)| function.body.instructions())
        .collect();
    assert!(instructions.iter().any(|instruction| matches!(
        instruction,
        mojito::mir::MirInstr::MakeVariant {
            index: mojito::types::VariantIndex::Expr(_),
            ..
        }
    )));
}

#[test]
fn variant_pack_forwarding_through_a_generic_def_runs() {
    // `Variant` is an ordinary variadic struct applied over an enclosing
    // generic's own parameters. Each template serves every call: the pack
    // spread into `first_variant`'s result closes per call, and `wrap`'s
    // overloaded generic constructor is selected from the template.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "from std.utils import Variant\n\ndef first_variant[*Ts: Movable]() -> Variant[*Ts]:\n    return Variant[*Ts](3)\n\ndef wrap[T: Movable](var x: T) -> Variant[T, String]:\n    return Variant[T, String](x^)\n\ndef main():\n    var value = first_variant[Int, String]()\n    print(value.isa[Int]())\n    var wrapped = wrap(True)\n    print(wrapped.isa[Bool](), wrapped.isa[String]())\n",
            std::path::Path::new("/tmp/mojito_variant_type_pack.mojo"),
        )
        .expect("variadic-struct pack forwarding through generic defs");
    let output = compiler.execute(&program).expect("run the forwarded packs");
    assert_eq!(output.output, "True\nTrue False\n");
}

#[test]
fn pack_spread_into_own_pack_method_is_template_served() {
    // A pack-keyed `def` spreading its collector into a method's own-pack
    // collector, on an instance or through the type, is served by its
    // template: the spread closes per call below MIR.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "struct Sink:\n    def __init__(out self):\n        pass\n\n    def take[*Ts: Writable](self, *a: *Ts):\n        print(\"take\", a.__len__())\n\n    def drain[*Ts: Copyable & Writable](self, var *a: *Ts):\n        print(\"drain\", a.__len__())\n\ndef fwd[*Ts: Writable](*a: *Ts):\n    var s = Sink()\n    s.take(*a)\n    Sink.take(s, *a)\n\ndef owned[*Ts: Copyable & Writable](var *a: *Ts):\n    Sink().drain(*a^)\n\ndef main():\n    fwd(1, \"x\")\n    owned(1, 2.5, True)\n",
            std::path::Path::new("/tmp/mojito_pack_spread_into_method.mojo"),
        )
        .expect("a pack spread into an own-pack method");
    let output = compiler.execute(&program).expect("run the served spreads");
    assert_eq!(output.output, "take 2\ntake 2\ndrain 3\n");
}

#[test]
fn pack_spread_into_writer_write_is_template_served() {
    // `write` resolves to `String`'s own `write[*Ts]` and, through `W:
    // Writer`, to the bundled trait's requirement, so a spread into either
    // is served by the spreading `def`'s template.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def render[*Ts: Writable](*a: *Ts) -> String:\n    var s = String()\n    s.write(*a)\n    return s\n\ndef into[W: Writer, *Ts: Writable](mut w: W, *a: *Ts):\n    w.write(*a)\n\ndef main():\n    print(render(1, \"x\", 2.5))\n    var s = String()\n    into(s, 1, \"x\", 2.5)\n    print(s)\n",
            std::path::Path::new("/tmp/mojito_pack_spread_into_write.mojo"),
        )
        .expect("a pack spread into Writer.write");
    let output = compiler.execute(&program).expect("run the served spreads");
    assert_eq!(output.output, "1x2.5\n1x2.5\n");
}

#[test]
fn pack_spread_into_string_format_is_template_served() {
    // A literal's `format` is the bundled stand-in's static call and a
    // String's the declared `String.format`, so a spread into either is
    // served by the spreading `def`'s template, as is the bundled formatter's
    // own static-method spread (`_FormatUtils.format_to_runtime(w, f, *args)`).
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def lit[*Ts: Writable](*a: *Ts) -> String:\n    return \"{} and {}\".format(*a)\n\ndef str[*Ts: Writable](s: String, *a: *Ts) raises -> String:\n    return s.format(*a)\n\ndef main() raises:\n    print(lit(1, \"x\"))\n    print(str(\"{1}-{0!r}\", 2.5, True))\n",
            std::path::Path::new("/tmp/mojito_pack_spread_into_format.mojo"),
        )
        .expect("a pack spread into format");
    let output = compiler.execute(&program).expect("run the served spreads");
    assert_eq!(output.output, "1 and x\nTrue-Float64(2.5)\n");
}

#[test]
fn pack_spread_into_static_method_after_arguments_is_template_served() {
    // A static's collector takes a spread after leading arguments, and an
    // explicit `[*Ts]` forwards the pack into a static's result type.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "struct B[*Ts: Writable](Movable):\n    var n: Int\n\n    def __init__(out self, n: Int):\n        self.n = n\n\nstruct U:\n    @staticmethod\n    def inner[*Ts: Writable](mut w: String, n: Int, *args: *Ts):\n        comptime for i in range(Ts.length):\n            args[i].write_to(w)\n\n    @staticmethod\n    def mk[*Ts: Writable](n: Int) -> B[*Ts]:\n        return B[*Ts](n + Ts.length)\n\ndef outer[*Ts: Writable](*args: *Ts) -> String:\n    var b = String()\n    U.inner(b, U.mk[*Ts](1).n, *args)\n    return b^\n\ndef main():\n    print(outer(3, \"y\", True))\n",
            std::path::Path::new("/tmp/mojito_pack_spread_into_static.mojo"),
        )
        .expect("a pack spread into a static collector");
    let output = compiler.execute(&program).expect("run the served spread");
    assert_eq!(output.output, "3yTrue\n");
}

#[test]
fn pack_def_beside_scalar_value_binder_is_template_served() {
    // A `Float64`, `StringLiteral`, or `UInt` binder beside a type pack, or
    // alone, is bound from the explicit application's brackets, so the
    // template serves every call and nothing clones.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def show[scale: Float64, *Ts: Writable](*args: *Ts):\n    comptime for i in range(args.__len__()):\n        print(args[i], scale)\n\ndef tag[label: StringLiteral, *Ts: Writable](*args: *Ts):\n    comptime for i in range(args.__len__()):\n        print(label, args[i])\n\ndef count[n: UInt, *Ts: Writable](*args: *Ts) -> UInt:\n    return n + UInt(args.__len__())\n\ndef half[x: Float64]() -> Float64:\n    return x / 2.0\n\ndef main():\n    show[1.5](1, \"a\")\n    tag[\"t\"](2)\n    print(count[4](1, 2, 3))\n    print(half[3.0]())\n",
            std::path::Path::new("/tmp/mojito_pack_scalar_value_binder.mojo"),
        )
        .expect("a scalar value binder beside a pack");
    let output = compiler.execute(&program).expect("run the served defs");
    assert_eq!(output.output, "1 1.5\na 1.5\nt 2\n7\n1.5\n");
}

#[test]
fn pack_def_unkept_loop_is_template_served() {
    // A type-pack `def` is served by its template whatever its body holds:
    // a display element reading a field off a method's result, and a
    // loop-body binding applying a `def` to the index, are evaluated per
    // instance, beside the pack or not, and nothing clones.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "@fieldwise_init\nstruct P(Copyable, Movable):\n    var v: Int\n\n    def twin(self) -> P:\n        return P(self.v * 2)\n\ndef twice(n: Int) -> Int:\n    return n * 2\n\ndef fields[*Ts: Writable](*args: *Ts):\n    comptime for p in [P(1).twin().v, 5]:\n        print(p, len(args))\n\ndef squares[*Ts: Writable](*args: *Ts):\n    comptime for i in range(args.__len__()):\n        comptime sq = twice(i)\n        print(sq, args[i])\n\ndef plain[n: Int]():\n    comptime for i in range(n):\n        comptime sq = twice(i)\n        print(sq)\n\ndef main():\n    fields(1, \"a\")\n    squares(7, \"b\")\n    plain[2]()\n",
            std::path::Path::new("/tmp/mojito_pack_def_unkept_loop.mojo"),
        )
        .expect("a pack def whose loop the template serves");
    let output = compiler.execute(&program).expect("run the served defs");
    assert_eq!(output.output, "2 2\n5 2\n0 7\n2 b\n0\n2\n");
}

#[test]
fn pack_spread_into_struct_pack_method_is_template_served() {
    // A variadic struct's method collecting the struct's own pack
    // (`*b: *Self.Ts`) takes a spread of a forwarding `def`'s collector over
    // `V[*Ts]`, served by the template.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "struct V[*Ts: Writable & Movable]:\n    def __init__(out self):\n        pass\n\n    def put(self, *b: *Self.Ts):\n        comptime for i in range(b.__len__()):\n            print(i, b[i])\n\n    def own(self, var *b: *Self.Ts):\n        print(\"own\", b.__len__())\n\ndef fwd[*Ts: Writable & Movable](*a: *Ts):\n    V[*Ts]().put(*a)\n\ndef fwd_own[*Ts: Writable & Movable](var *a: *Ts):\n    V[*Ts]().own(*a^)\n\ndef main():\n    fwd(1, \"x\")\n    fwd_own(2.5)\n    V[Int, String]().put(3, \"z\")\n",
            std::path::Path::new("/tmp/mojito_pack_spread_into_struct_pack.mojo"),
        )
        .expect("a pack spread into a struct-pack collector");
    let output = compiler.execute(&program).expect("run the served spreads");
    assert_eq!(output.output, "0 1\n1 x\nown 1\n0 3\n1 z\n");
}

#[test]
fn inferred_comptime_keyed_def_call_in_an_abstract_body_is_accepted() {
    // `show(x)` in `forward`'s own body infers `T := T`, which no discovery
    // round can serve. The call stays on `show`'s stub, but `forward`'s
    // abstract body runs only through an abstract reference, and there is
    // none. The closed call in `main` runs through its clone.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def show[T: Copyable](x: T):\n    comptime if T == Int:\n        print(\"int\")\n\ndef forward[T: Copyable](x: T):\n    show(x)\n\ndef main():\n    show(3)\n",
            std::path::Path::new("/tmp/mojito_abstract_comptime_keyed_call.mojo"),
        )
        .expect("an abstract inferred call to a compile-time-keyed def");
    let output = compiler.execute(&program).expect("run the served call");
    assert_eq!(output.output, "int\n");
}

#[test]
fn generic_def_passed_as_a_function_value_is_rejected() {
    // A generic `def` is not a non-generic function value: the pin infers no
    // specialization from the parameter it is passed to, so the call is
    // rejected at the argument.
    let compiler = Compiler::default();
    let error = compiler
        .compile_source(
            "def show[T: Copyable](x: T):\n    comptime if T == Int:\n        print(\"int\")\n\ndef forward[T: Copyable](x: T):\n    show(x)\n\ndef apply(f: def (Int) thin -> None, x: Int):\n    f(x)\n\ndef main():\n    apply(forward, 3)\n",
            std::path::Path::new("/tmp/mojito_unserved_comptime_keyed_call.mojo"),
        )
        .expect_err("a generic def passed as a function value");
    assert!(
        matches!(
            error,
            CompilerError::Type(mojito::TypeError::BadCall { .. })
        ) && error
            .to_string()
            .contains("cannot be converted from the generic function"),
        "{error}"
    );
}

#[test]
fn a_generic_struct_method_calls_a_comptime_keyed_def_through_its_clones() {
    // `Box[T].f` keys nothing itself, but the `show` it calls does: the
    // erased template body keeps the call on `show`'s stub, and each closed
    // instance reaches its own clone of `f`, where `Self.T` is concrete.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def show[T: Copyable](x: T):\n    comptime if T == Int:\n        print(\"int\")\n    else:\n        print(\"other\")\n\nstruct Box[T: Copyable & Deinitable](Deinitable):\n    var x: Self.T\n\n    def __init__(out self, x: Self.T):\n        self.x = x.copy()\n\n    def f(self):\n        show(self.x)\n\ndef main():\n    Box[Int](3).f()\n    Box[Float64](1.5).f()\n",
            std::path::Path::new("/tmp/mojito_struct_method_comptime_keyed_call.mojo"),
        )
        .expect("a generic struct method calling a compile-time-keyed def");
    let output = compiler.execute(&program).expect("run both instances");
    assert_eq!(output.output, "int\nother\n");
}

#[test]
fn an_unavailable_method_does_not_reject_its_instance() {
    // `f` reaches `show`'s stub, and `Box[Plain]` mints no clone of it — but
    // only because its `where` clause is false there, so no call can reach
    // the erased body either. Withholding a method is not failing to serve
    // it, and the program the pin accepts must still compile.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def show[T: Copyable](x: T):\n    comptime if T == Int:\n        print(\"int\")\n    else:\n        print(\"other\")\n\n@fieldwise_init\nstruct Plain(Copyable, ImplicitlyCopyable, Movable, Deinitable):\n    var n: Int\n\nstruct Box[T: Copyable & Deinitable](Deinitable):\n    var x: Self.T\n\n    def __init__(out self, x: Self.T):\n        self.x = x.copy()\n\n    def f(self) where conforms_to(Self.T, Writable):\n        show(self.x)\n\ndef main():\n    var b = Box[Plain](Plain(1))\n    print(\"built\")\n",
            std::path::Path::new("/tmp/mojito_struct_method_unavailable_instance.mojo"),
        )
        .expect("an instance that withholds the stub-reaching method");
    let output = compiler.execute(&program).expect("run the program");
    assert_eq!(output.output, "built\n");
}

#[test]
fn a_nested_generic_def_reaches_a_comptime_keyed_clone() {
    // `inner` keys nothing itself, so nothing used to specialize it and its
    // `show(y)` stayed on the stub. Reaching a stub now makes it specialize
    // per call, and each instance's body reaches `show`'s own clone.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def show[T: Copyable](x: T):\n    comptime if T == Int:\n        print(\"int\")\n    else:\n        print(\"other\")\n\ndef main():\n    def inner[U: Copyable](y: U):\n        show(y)\n    inner(2)\n    inner(1.5)\n",
            std::path::Path::new("/tmp/mojito_nested_comptime_keyed_call.mojo"),
        )
        .expect("a nested generic def calling a compile-time-keyed def");
    let output = compiler.execute(&program).expect("run both instances");
    assert_eq!(output.output, "int\nother\n");
}

#[test]
fn an_inferred_nested_comptime_keyed_def_specializes_per_call() {
    // The lexical pass resolves a nested call from source syntax alone, so an
    // inferred `keyed(2)` had no arguments to select an arm with. The
    // template now stands for the discovery check, which records the
    // instantiation the next round mints.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def main():\n    def keyed[U: Copyable](y: U):\n        comptime if U == Int:\n            print(\"int\")\n        else:\n            print(\"other\")\n    keyed(2)\n    keyed(True)\n    keyed[Int](7)\n",
            std::path::Path::new("/tmp/mojito_nested_keyed_def.mojo"),
        )
        .expect("an inferred call to a compile-time-keyed nested def");
    let output = compiler.execute(&program).expect("run every instance");
    assert_eq!(output.output, "int\nother\nint\n");
}

#[test]
fn a_nested_generic_def_in_a_generic_body_reaches_the_clone() {
    // The enclosing body specializes first, so the nested `def` is registered
    // and scanned once per clone of `outer` — each with its own source, and
    // therefore its own recorded instantiation of `show`.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def show[T: Copyable](x: T):\n    comptime if T == Int:\n        print(\"int\")\n    else:\n        print(\"other\")\n\ndef outer[T: Copyable](x: T):\n    def inside[U: Copyable](y: U):\n        show(y)\n    inside(x)\n\ndef main():\n    outer(3)\n    outer(1.5)\n",
            std::path::Path::new("/tmp/mojito_nested_in_generic_body.mojo"),
        )
        .expect("a nested generic def inside a generic def");
    let output = compiler.execute(&program).expect("run both clones");
    assert_eq!(output.output, "int\nother\n");
}

#[test]
fn a_nested_generic_def_declared_but_never_called_is_accepted() {
    // Nothing runs the body, so nothing has to reach `show`'s clone: the
    // template is dead and disappears, as an uncalled top-level one does.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def show[T: Copyable](x: T):\n    comptime if T == Int:\n        print(\"int\")\n\ndef main():\n    def inner[U: Copyable](y: U):\n        show(y)\n    print(\"done\")\n",
            std::path::Path::new("/tmp/mojito_nested_uncalled.mojo"),
        )
        .expect("an uncalled nested generic def reaching a stub");
    let output = compiler.execute(&program).expect("run the program");
    assert_eq!(output.output, "done\n");
}

#[test]
fn view_temporaries_live_for_their_statement() {
    // A `ref[self]`-returning call chains on a temporary receiver (the
    // temporary is materialized for the statement), a discarded reference
    // result needs no copy, and a subscript view passed straight to a method
    // at its source's last use keeps the source alive through the call.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "from std.format._utils import FormatStruct\n\n@fieldwise_init\nstruct P(Writable, Movable):\n    var x: Int\n    def write_to(self, mut writer: Some[Writer]):\n        FormatStruct(writer, \"P\").params(1).fields(self.x)\n\ndef main():\n    print(P(3))\n    var s = String(\"hello\")\n    var out = String()\n    out.write(s[byte=1:3])\n    print(out)\n",
            std::path::Path::new("/tmp/mojito_view_temporaries.mojo"),
        )
        .expect("view temporaries");
    let output = compiler
        .execute(&program)
        .expect("run the view temporaries");
    assert_eq!(output.output, "P[1](3)\nel\n");
}

#[test]
fn view_temporary_argument_stales_at_a_later_source_mutation() {
    // A subscript view temporary passed as an argument lends its source's
    // owned interior (`s["bytes"]`): a later argument mutating the source
    // stales it, and the call's read of it is rejected, as at the pin.
    // (Pinned here, on the linked pipeline, because the
    // `assets/ownership_error` seam group checks without the prelude, where
    // the nominal `String` is not a known type.)
    let compiler = Compiler::default();
    let error = compiler
        .compile_source(
            "def grow(mut s: String) -> Int:\n    s += \"zz\"\n    return 1\n\ndef main():\n    var s = String(\"hello\")\n    var out = String()\n    out.write(s[byte=1:3], grow(s))\n    print(out)\n",
            std::path::Path::new("/tmp/mojito_view_temporary_source_mutation.mojo"),
        )
        .expect_err("the view temporary must be stale at the call");
    assert!(matches!(error, CompilerError::Ownership(_)), "{error:?}");
    assert!(
        error
            .to_string()
            .contains("use of invalidated interior reference 's[\"bytes\"]'"),
        "{error}"
    );
}

#[test]
fn generic_methods_instantiate_from_their_templates_on_every_struct() {
    // A method-level type parameter on an ordinary generic instance decides
    // its `comptime if` per call, the instance's argument bound beside the
    // call's, and a method-level pack on a non-generic struct is inferred
    // from the overflow arguments and its loop unrolled per call, each from
    // the method's template.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "struct Box[T: Copyable & Deinitable](Copyable, Movable):\n    var value: Self.T\n\n    def __init__(out self, var value: Self.T):\n        self.value = value^\n\n    def kind[U: AnyType](self) -> Int:\n        comptime if U == Self.T:\n            return 2\n        comptime if U == Int:\n            return 1\n        return 0\n\nstruct Plain(Movable):\n    var n: Int\n\n    def __init__(out self):\n        self.n = 0\n\n    def fields[*Ts: Writable](mut self, *args: *Ts):\n        comptime for i in range(Ts.length):\n            self.n += 1\n\ndef main():\n    var b = Box[Bool](True)\n    print(b.kind[Int](), b.kind[Bool](), b.kind[String]())\n    var p = Plain()\n    p.fields(1, \"a\", True)\n    print(p.n)\n",
            std::path::Path::new("/tmp/mojito_template_methods.mojo"),
        )
        .expect("template-served methods");
    let output = compiler
        .execute(&program)
        .expect("run the template-served methods");
    assert_eq!(output.output, "1 2 0\n3\n");
}

#[test]
fn variant_requires_import_and_checks_projection_tags() {
    let compiler = Compiler::default();
    let unimported = compiler
        .compile_unlinked("def main():\n    var value = Variant[Int, String](7)\n")
        .expect_err("Variant is not a prelude type");
    assert!(matches!(
        unimported,
        CompilerError::Type(mojito::TypeError::UndefinedVariable(name)) if name == "Variant"
    ));

    let program = compiler
        .compile_source(
            "from std.utils import Variant\n\ndef main():\n    var value = Variant[Int, String](7)\n    print(value[String])\n",
            std::path::Path::new("/tmp/mojito_variant_wrong_tag.mojo"),
        )
        .expect("wrong active tag is a runtime check");
    let error = compiler
        .execute(&program)
        .expect_err("typed projection must check the active tag");
    // The library's subscript tests the tag and aborts, as at the pin.
    assert!(
        error.to_string().contains("get: wrong variant type"),
        "{error}"
    );
}

#[test]
fn variant_type_queries_take_and_replace_have_checked_ownership_semantics() {
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "from std.utils import Variant\n\ndef main():\n    var value = Variant[Int, String](7)\n    print(value.is_type_supported[Int](), value.is_type_supported[Float64]())\n    var old = value.replace[String, Int](\"seven\")\n    print(old, value[String])\n    var taken = value.unwrap[String]()\n    print(taken)\n    var unchecked = Variant[Int, String](9)\n    var unsafe_old = unchecked.unsafe_replace[String, Int](\"nine\")\n    var unsafe_taken = unchecked.unsafe_unwrap[String]()\n    print(unsafe_old, unsafe_taken)\n",
            std::path::Path::new("/tmp/mojito_variant_take_replace.mojo"),
        )
        .expect("compile Variant take/replace operations");
    let execution = compiler
        .execute(&program)
        .expect("execute Variant take/replace operations");
    assert_eq!(execution.output, "True False\n7 seven\nseven\n9 nine\n");

    // As at the pin, the alternative's constraint fails when the elaborator
    // instantiates the operation for the instance, not at the check.
    let unsupported = compiler
        .compile_source(
            "from std.utils import Variant\n\ndef main():\n    var value = Variant[Int, String](7)\n    _ = value.unwrap[Float64]()\n",
            std::path::Path::new("/tmp/mojito_variant_unsupported_take.mojo"),
        )
        .expect("the template checks");
    let unsupported = compiler
        .execute(&unsupported)
        .expect_err("an unsupported Variant alternative fails its instantiation");
    assert!(
        matches!(unsupported, CompilerError::Elaborate(_))
            && unsupported
                .to_string()
                .contains("Type does not exist in Variant"),
        "{unsupported}"
    );

    // `unwrap` takes `deinit self`: a plain-local receiver without `^` is an
    // implicit copy, legal only when the Variant is `ImplicitlyCopyable`
    // (every alternative is) — there is no last-use move, as upstream. A
    // transferred (`^`) receiver makes any later use an ownership error.
    let implicit_copy = compiler
        .compile_source(
            "from std.utils import Variant\n\ndef main():\n    var value = Variant[Int, List[Int]](7)\n    _ = value.unwrap[Int]()\n",
            std::path::Path::new("/tmp/mojito_variant_implicit_copy_take.mojo"),
        )
        .expect_err("a non-ImplicitlyCopyable Variant receiver must be transferred");
    assert!(matches!(
        implicit_copy,
        CompilerError::Type(mojito::TypeError::ImplicitCopy { .. })
    ));
    let moved = compiler
        .compile_source(
            "from std.utils import Variant\n\ndef main():\n    var value = Variant[Int, List[Int]](7)\n    _ = value^.unwrap[Int]()\n    print(value.isa[Int]())\n",
            std::path::Path::new("/tmp/mojito_variant_use_after_take.mojo"),
        )
        .expect_err("Variant.unwrap consumes its transferred receiver");
    assert!(matches!(moved, CompilerError::Ownership(_)));
    let copied = compiler
        .compile_source(
            "from std.utils import Variant\n\ndef main():\n    var value = Variant[Int, String](7)\n    print(value.unwrap[Int](), value.isa[Int]())\n",
            std::path::Path::new("/tmp/mojito_variant_copy_before_take.mojo"),
        )
        .expect("an ImplicitlyCopyable Variant copies its consumed receiver");
    assert_eq!(
        compiler.execute(&copied).expect("execute").output,
        "7 True\n"
    );

    let wrong_tag = compiler
        .compile_source(
            "from std.utils import Variant\n\ndef main():\n    var value = Variant[Int, String](7)\n    _ = value.unwrap[String]()\n",
            std::path::Path::new("/tmp/mojito_variant_wrong_take_tag.mojo"),
        )
        .expect("a checked take tests its dynamic tag at runtime");
    let wrong_tag = compiler
        .execute(&wrong_tag)
        .expect_err("checked Variant.take must abort on a tag mismatch");
    assert!(matches!(
        wrong_tag,
        CompilerError::Runtime(mojito::RuntimeError::Abort(message))
            if message == "taking the wrong type!"
    ));

    let wrong_replace_tag = compiler
        .compile_source(
            "from std.utils import Variant\n\ndef main():\n    var value = Variant[Int, String](7)\n    _ = value.replace[String, String](\"replacement\")\n",
            std::path::Path::new("/tmp/mojito_variant_wrong_replace_tag.mojo"),
        )
        .expect("a checked replace validates its dynamic output tag at runtime");
    let wrong_replace_tag = compiler
        .execute(&wrong_replace_tag)
        .expect_err("checked Variant.replace must abort on a tag mismatch");
    assert!(matches!(
        wrong_replace_tag,
        CompilerError::Runtime(mojito::RuntimeError::Abort(message))
            if message == "taking out the wrong type!"
    ));
}

#[test]
fn variant_protocols_are_conditioned_on_every_alternative() {
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "from std.utils import Variant\n\n@fieldwise_init\nstruct Styled(Writable):\n    var value: Int\n    def write_to(self, mut writer: Some[Writer]):\n        writer.write(\"styled=\", self.value)\n    def write_repr_to(self, mut writer: Some[Writer]):\n        writer.write(\"Styled[\", self.value, \"]\")\n\ndef main():\n    var left = Variant[Int, UInt](7)\n    var same = Variant[Int, UInt](7)\n    var other = Variant[Int, UInt](UInt(7))\n    print(hash(left) == hash(same), hash(left) == hash(other))\n    var styled = Variant[Styled, Int](Styled(4))\n    print(String(styled), repr(styled))\n    var copied = left\n    print(copied == left)\n",
            std::path::Path::new("/tmp/mojito_variant_protocols.mojo"),
        )
        .expect("all alternatives satisfy the requested Variant protocols");
    let execution = compiler
        .execute(&program)
        .expect("execute conditional Variant protocols");
    assert_eq!(
        execution.output,
        "True False\nstyled=4 Variant[Styled, SIMD[DType.int, 1]](Styled[4])\nTrue\n"
    );

    for (name, body, expected_trait) in [
        ("hash", "print(hash(value))", "Hashable"),
        ("write", "print(value)", "Writable"),
        ("equality", "print(value == value)", "Equatable"),
    ] {
        let source = format!(
            "from std.utils import Variant\n\n@fieldwise_init\nstruct Opaque:\n    var value: Int\n\ndef main():\n    var value = Variant[Int, Opaque](Opaque(1))\n    {body}\n"
        );
        let error = compiler
            .compile_source(
                &source,
                std::path::Path::new(&format!("/tmp/mojito_variant_non_{name}.mojo")),
            )
            .expect_err("one unsupported alternative must disable the protocol");
        match expected_trait {
            "Equatable" | "Writable" => assert!(matches!(error, CompilerError::Type(_))),
            trait_name => assert!(matches!(
                error,
                CompilerError::Type(mojito::TypeError::TraitNotSatisfied {
                    trait_name: found,
                    ..
                }) if found == trait_name
            )),
        }
    }

    let noncopyable = compiler
        .compile_source(
            "from std.utils import Variant\n\n@fieldwise_init\nstruct MoveOnly:\n    var value: Int\n\ndef main():\n    var value = Variant[Int, MoveOnly](MoveOnly(1))\n    var copied = value\n    print(copied.isa[MoveOnly]())\n",
            std::path::Path::new("/tmp/mojito_variant_noncopyable.mojo"),
        )
        .expect_err("a Variant is Copyable only when every alternative is Copyable");
    assert!(matches!(noncopyable, CompilerError::Type(_)));

    let nondeletable = compiler
        .compile_source(
            "from std.utils import Variant\n\nstruct Linear(Deinitable where False):\n    pass\n\ndef require_deletable[T: Deinitable]():\n    pass\n\ndef main():\n    require_deletable[Variant[Int, Linear]]()\n",
            std::path::Path::new("/tmp/mojito_variant_nondeletable.mojo"),
        )
        .expect_err("a Variant is deletable only when every alternative is deletable");
    assert!(matches!(nondeletable, CompilerError::Type(_)));
}

#[test]
fn pipeline_verifies_typed_mir_before_execution() {
    // The verification stage sits between checking and ownership: a healthy
    // program compiles, and the dedicated error variant renders findings as a
    // compiler invariant report rather than a user diagnostic.
    let compiler = Compiler::default();
    compiler
        .compile_source(
            "def main():\n    var x = 1\n    print(x)\n",
            std::path::Path::new("/tmp/mojito_verify_stage.mojo"),
        )
        .expect("a checked program passes MIR verification");
    let rendered = CompilerError::Verify(vec![
        "fn 'main': register r1 has no checked type".to_string(),
    ])
    .to_string();
    assert!(rendered.contains("invalid checked program"));
    assert!(rendered.contains("register r1"));
}

#[test]
fn inferred_polymorphic_recursion_reports_specialization_divergence() {
    // `wrap` is served by its template, so checking converges; each instance
    // the elaborator demands names one deeper `List[…]`, and the instance
    // budget stops the expansion with a diagnostic instead of an endless run.
    // `T` is `Deinitable`, or the list temporary is abandoned, as at the pin.
    let compiler = Compiler::default();
    let program = compiler
        .compile_unlinked(
            "def wrap[T: Copyable & Deinitable](x: T, depth: Int) -> Int:\n    if depth <= 0:\n        return 0\n    return wrap([x.copy()], depth - 1)\n\ndef main():\n    print(wrap(1, 3))\n",
        )
        .expect("the template-served recursion checks");
    let message = compiler
        .execute(&program)
        .expect_err("inferred polymorphic recursion cannot converge")
        .to_string();
    // The diagnostic names the instance whose demand crosses the budget,
    // `wrap`'s or one it reaches (its list display's constructor).
    assert!(message.contains("instance budget"), "{message}");
}

#[test]
fn keyed_recursion_under_a_runtime_if_stops_at_the_instance_budget() {
    // `rep[n]` demands `rep[n - 1]` under a run-time `if`, so a compile-time
    // evaluation demands one concrete instance per value without end: the
    // pin expands it until killed, and the instance budget stops Mojito's.
    let compiler = Compiler::default();
    let message = compiler
        .compile_unlinked(
            "def rep[n: Int]() -> Int:\n    if n == 0:\n        return 0\n    return n + rep[n - 1]()\n\ncomptime R = rep[3]()\n\ndef main():\n    print(R)\n",
        )
        .and_then(|program| compiler.execute(&program))
        .expect_err("the keyed recursion cannot converge")
        .to_string();
    assert!(message.contains("instance budget"), "{message}");
}

#[test]
fn owned_iteration_requires_deinitable_elements() {
    // Current Mojo bounds owned iteration at `Movable & Deinitable` elements.
    // A linear List rejects at iterator selection (the bundled
    // `__iter__(var self)` where clause fails for the specialization), a user
    // iterator yielding linear elements rejects at the element gate, and both
    // reject regardless of exhaustion — the pre-alignment linear-element
    // extension is gone.
    let compiler = Compiler::default();
    let exhaustive = "@explicit_destroy(\"close Conn\")\nstruct Conn(Movable, Deinitable where False):\n    var id: Int\n\n    def __init__(out self, id: Int):\n        self.id = id\n\n    def close(deinit self):\n        print(\"close\", self.id)\n\ndef main():\n    var conns: List[Conn] = [Conn(1), Conn(2)]\n    for var item in conns^:\n        item^.close()\n";
    let escaping = format!("{exhaustive}        break\n");
    for source in [exhaustive.to_string(), escaping] {
        let error = compiler
            .compile_unlinked(&source)
            .expect_err("linear owned iteration");
        let CompilerError::Type(mojito::TypeError::Unsupported(message)) = error else {
            panic!("expected the owned-iteration bound rejection, got {error:?}");
        };
        assert!(
            message.contains("requires 'Movable & Deinitable' elements"),
            "{message}"
        );
    }

    let user_iterator = "@explicit_destroy(\"close Conn\")\nstruct Conn(Movable, Deinitable where False):\n    var id: Int\n\n    def __init__(out self, id: Int):\n        self.id = id\n\n    def close(deinit self):\n        print(\"close\", self.id)\n\nstruct Drain(Iterator, Movable):\n    comptime Element = Conn\n    var remaining: Int\n\n    def __init__(out self, remaining: Int):\n        self.remaining = remaining\n\n    def __next__(mut self) raises StopIteration -> Conn:\n        if self.remaining == 0:\n            raise StopIteration()\n        self.remaining -= 1\n        return Conn(self.remaining)\n\nstruct Bucket(Movable):\n    var count: Int\n\n    def __init__(out self, count: Int):\n        self.count = count\n\n    def __iter__(var self) -> Drain:\n        return Drain(self.count)\n\ndef main():\n    var bucket = Bucket(2)\n    for var item in bucket^:\n        item^.close()\n";
    let error = compiler
        .compile_unlinked(user_iterator)
        .expect_err("linear user iterator");
    let CompilerError::Type(mojito::TypeError::Unsupported(message)) = error else {
        panic!("expected the owned-iteration element gate, got {error:?}");
    };
    assert!(
        message.contains("non-Deinitable 'Conn' cannot be consumed implicitly"),
        "{message}"
    );
    // The rejection names the element's declared obligation.
    assert!(message.contains("(close Conn)"), "{message}");
}

#[test]
fn owned_pack_iteration_over_linear_elements_is_rejected() {
    // A `var` binder over an owned collector of linear elements copies each
    // element, which a non-`ImplicitlyCopyable` element refuses, as on the
    // pin ("value of type 'Conn' cannot be implicitly copied"), whether the
    // loop consumes every element or leaves early.
    let compiler = Compiler::default();
    let exhaustive = "@explicit_destroy(\"close Conn\")\nstruct Conn(Movable, Deinitable where False):\n    var id: Int\n\n    def __init__(out self, id: Int):\n        self.id = id\n\n    def close(deinit self):\n        print(\"close\", self.id)\n\ndef consume(var *conns: Conn):\n    for var item in conns^:\n        item^.close()\n\ndef main():\n    consume(Conn(1), Conn(2))\n";
    let escaping = exhaustive.replace(
        "        item^.close()\n",
        "        item^.close()\n        break\n",
    );
    for source in [exhaustive, escaping.as_str()] {
        let error = compiler
            .compile_unlinked(source)
            .expect_err("a var binder over linear elements");
        assert!(
            matches!(
                &error,
                CompilerError::Type(mojito::TypeError::TraitNotSatisfied { trait_name, .. })
                    if trait_name == "ImplicitlyCopyable"
            ),
            "{error:?}"
        );
    }
}

#[test]
fn compiled_program_retains_and_emits_its_verified_mir() {
    let compiler = Compiler::default();
    let compiled = compiler
        .compile_unlinked("def main():\n    print(42)\n")
        .expect("compile");
    assert!(compiled.mir().invariant_errors.is_empty());
    let first = compiled.emit_mir().expect("emit MIR");
    let second = compiled.emit_mir().expect("repeat emission");
    assert_eq!(first, second);
    assert!(first.ends_with('\n'));
    assert!(!first.ends_with("\n\n"));
}

#[test]
fn compiled_program_caches_one_elaborated_backend_artifact() {
    let compiler = Compiler::default();
    let compiled = compiler
        .compile_unlinked("def main():\n    print(42)\n")
        .expect("compile");
    assert!(std::ptr::eq(
        compiled.drop_elaborated_mir(),
        compiled.drop_elaborated_mir()
    ));
    assert!(compiled.drop_elaborated_mir().invariant_errors.is_empty());
    let emitted = compiled.emit_mir().expect("emit MIR");
    let execution = compiler.execute(&compiled).expect("execute");
    assert_eq!(execution.output, "42\n");
    assert!(emitted.starts_with("mojito-mir"));
}

#[test]
fn type_names_accept_applied_pack_elements_and_nested_spellings() {
    // A `Tuple[...]` or `SIMD[...]` application as a type-pack element, and
    // `_unqualified_type_name` spelling a minted value specialization at
    // every nesting level with `True`/`False` value arguments.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "from std.format._utils import TypeNames\nfrom std.reflection.type_info import _unqualified_type_name\n\nstruct Flag[b: Bool](Copyable, Movable):\n    var v: Int\n\n    def __init__(out self):\n        self.v = 0\n\ndef main():\n    print(TypeNames[Tuple[Int, Bool]]())\n    print(TypeNames[SIMD[DType.int, 4]]())\n    print(_unqualified_type_name[Dict[String, Int]]())\n    print(_unqualified_type_name[Optional[Set[Int]]]())\n    print(_unqualified_type_name[List[Flag[True]]]())\n",
            std::path::Path::new("/tmp/mojito_type_names_applied.mojo"),
        )
        .expect("compile the applied pack elements");
    let output = compiler
        .execute(&program)
        .expect("run the applied pack elements");
    assert_eq!(
        output.output,
        "Tuple[SIMD[DType.int, 1], Bool]\nSIMD[DType.int, 4]\nDict[String, SIMD[DType.int, 1], DefaultHashBuilder[AHasher[[0, 0, 0, 0] : SIMD[DType.uint64, 4]]]]\nOptional[Set[SIMD[DType.int, 1], DefaultHashBuilder[AHasher[[0, 0, 0, 0] : SIMD[DType.uint64, 4]]]]]\nList[Flag[True]]\n"
    );
}

#[test]
fn assigned_call_over_owned_interior_view_argument_rejects() {
    // `s.rstrip()` borrows `s`'s owned bytes, so a call assigned straight
    // back to `s` would replace the storage its argument still reads.
    let error = Compiler::default()
        .compile_unlinked(
            "def takes(v: StringSpan) -> String:\n    return String(v)\n\ndef main():\n    var s = String(\"abc  \")\n    s = takes(s.rstrip())\n    print(s)\n",
        )
        .expect_err("the call result aliases its view argument");
    assert_eq!(
        error.to_string(),
        "aliasing values passed immutably to 'v' argument and constructed as a result in 'takes' call"
    );
}

#[test]
fn assigned_call_over_plain_origin_view_argument_is_accepted() {
    // `StringSpan(s)` borrows `s` itself rather than an owned interior of it,
    // and the temporary's loan ends when the call returns.
    let compiler = Compiler::default();
    let program = compiler
        .compile_unlinked("def main():\n    var s = String(\"abc\")\n    s = String(StringSpan(s))\n    print(s)\n")
        .expect("a plain-origin view temporary does not alias the destination");
    let execution = compiler.execute(&program).expect("execute");
    assert_eq!(execution.output, "abc\n");
}

#[test]
fn a_type_pack_overload_declared_first_does_not_capture_a_keyed_call() {
    // The name-keyed template registry keeps one declaration per name, so
    // resolving every call of `kind` against it answered 99 here: the pack
    // clone ran for a call the checker gave to the keyed overload. Which
    // declaration serves a call is the request's to say, not the registry's.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def kind[*Ts: Copyable](*xs: *Ts) -> Int:\n    return 99\n\ndef kind[T: Copyable](a: T) -> Int:\n    comptime if T == Int:\n        return 1\n    else:\n        return 10\n\ndef main():\n    print(kind(3))\n    print(kind(True))\n",
            std::path::Path::new("/tmp/mojito_pack_overload_declared_first.mojo"),
        )
        .expect("a keyed overload declared after a type-pack one");
    let output = compiler.execute(&program).expect("run the keyed clones");
    assert_eq!(output.output, "1\n10\n");
}

#[test]
fn a_type_pack_overload_of_a_keyed_name_is_served_by_its_own_class() {
    // One name, two specialization classes. The keyed member bakes its
    // `comptime if` per argument type and the pack member specializes over
    // its element types; each call reaches the clone of the declaration the
    // checker selected.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def kind[T: Copyable](a: T) -> Int:\n    comptime if T == Int:\n        return 1\n    else:\n        return 10\n\ndef kind[*Ts: Copyable](*xs: *Ts) -> Int:\n    var n = 0\n    comptime for i in range(Ts.length):\n        n = n + 1\n    return n\n\ndef main():\n    print(kind(3))\n    print(kind(True))\n    print(kind(1, 2))\n    print(kind(1, True, 3))\n",
            std::path::Path::new("/tmp/mojito_mixed_overload_family.mojo"),
        )
        .expect("a compile-time-keyed def overloaded with a type-pack one");
    let output = compiler
        .execute(&program)
        .expect("run both classes' clones");
    assert_eq!(output.output, "1\n10\n2\n3\n");
}

#[test]
fn a_nullary_overload_beside_a_type_pack_one_is_told_apart_by_its_arguments() {
    // A variadic parameter is caller-visible but is spelled by neither the
    // request's parameter names nor its parameter types, so the pack member
    // and the nullary one both claim the empty list. Only whether the
    // request's arguments bind a declaration's parameters separates them.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def kind[T: Copyable](a: T) -> Int:\n    comptime if T == Int:\n        return 1\n    else:\n        return 10\n\ndef kind[*Ts: Copyable](*xs: *Ts) -> Int:\n    var n = 0\n    comptime for i in range(Ts.length):\n        n = n + 1\n    return n\n\ndef kind() -> Int:\n    return 77\n\ndef main():\n    print(kind(3))\n    print(kind(1, 2))\n    print(kind())\n",
            std::path::Path::new("/tmp/mojito_nullary_beside_pack_overload.mojo"),
        )
        .expect("a nullary overload sharing the family's empty parameter key");
    let output = compiler.execute(&program).expect("run each selected clone");
    assert_eq!(output.output, "1\n2\n77\n");
}

const TEMPLATE_TWO_TYPES: &str = "def tag[T: Copyable](x: T) -> Int:\n    return 7\n\ndef main():\n    print(tag(3))\n    print(tag(True))\n";

/// The `return` expressions of every generated clone of `template`.
fn clone_return_values<'a>(
    program: &'a mojito::compiler::CompiledProgram,
    template: &str,
) -> Vec<&'a mojito::checked::CheckedExpr> {
    let prefix = format!("{template}$");
    let tables = program.checked().tables();
    tables
        .roots()
        .iter()
        .filter_map(|root| tables.statement(*root))
        .filter_map(|node| match &node.op {
            mojito::checked::CheckedStmtOp::Def(def) if def.name.starts_with(&prefix) => {
                Some(&def.body)
            }
            _ => None,
        })
        .flatten()
        .filter_map(|statement| match &tables.statement(*statement)?.op {
            mojito::checked::CheckedStmtOp::Return(Some(value)) => tables.expression(*value),
            _ => None,
        })
        .collect()
}

/// One generic `def` per `comptime for` shape the elaborator unrolls.
const COMPTIME_FOR_SERVED: &str = "\
comptime L = [10, 20]

@fieldwise_init
struct Point:
    var x: Int
    var y: Int

def named[n: Int]():
    comptime for x in L:
        print(x + n)

def display[n: Int]():
    comptime for x in [n, n + 1]:
        comptime j = x * 2
        print(j)

def keyed[n: Int]():
    comptime for k in {n: 1, n + 1: 2}:
        print(k)

def pack[*vals: Int]():
    comptime for v in vals:
        print(v)

def bound[n: Int]():
    comptime k = n + 1
    comptime M = [n, k * 2]
    comptime for x in M:
        comptime for y in M:
            print(x + y)

def read[n: Int]():
    comptime M = [n, n * 2]
    comptime for x in M:
        print(x)
    comptime for i in range(len(M)):
        print(i)
    comptime if M[1] == 6:
        print(len(materialize[M]()))

def fields[T: AnyType]():
    comptime names = reflect[T].field_names()
    comptime for i in range(len(names)):
        print(materialize[names[i]]())
    comptime for name in reflect[T].field_names():
        print(name)

def whole[T: AnyType]():
    comptime names = reflect[T].field_names()
    var all = materialize[names]()
    print(len(all))

def twice(x: Int) -> Int:
    return x * 2

def applied[n: Int]():
    comptime for x in [twice(n), n]:
        print(x)

def built[T: AnyType]():
    comptime types = reflect[T].field_types()
    comptime for i in range(len(types)):
        comptime FT = types[i]
        comptime if conforms_to(FT, Defaultable & Deinitable & Writable):
            print(FT())

def main():
    named[1]()
    display[3]()
    keyed[5]()
    pack[7, 8]()
    bound[3]()
    read[3]()
    fields[Point]()
    whole[Point]()
    applied[4]()
    built[Point]()
";

#[test]
fn comptime_for_shapes_are_unrolled_per_instance() {
    let compile = |source: &str| {
        Compiler::default()
            .compile_source(source, std::path::Path::new("census.mojo"))
            .expect("compile")
    };
    let served = compile(COMPTIME_FOR_SERVED);
    assert_eq!(
        Compiler::default().execute(&served).expect("run").output,
        "11\n21\n6\n8\n5\n6\n7\n8\n6\n11\n11\n16\n3\n6\n0\n1\n2\nx\ny\nx\ny\n2\n8\n4\n0\n0\n"
    );
}

const TRAIT_DEFAULT_MEMBER: &str = "
trait T:
    def d(self) -> Int:
        return 7

    def r(self) -> Int: ...

@fieldwise_init
struct S(T):
    var x: Int

    def r(self) -> Int:
        return self.x

def main():
    print(S(1).d(), S(2).r())
";

#[test]
fn trait_default_body_is_one_member_node() {
    // The trait's op holds its member, its trait's method, built once, as
    // upstream's trait holds its member function; the method without a
    // default holds none.
    let program = Compiler::default()
        .compile_unlinked(TRAIT_DEFAULT_MEMBER)
        .expect("compile");
    let checked = program.checked();
    let tables = checked.tables();
    let methods = tables
        .roots()
        .iter()
        .filter_map(|root| tables.statement(*root))
        .find_map(|statement| match &statement.op {
            CheckedStmtOp::Trait(declaration) if declaration.name == "T" => {
                Some(declaration.methods.clone())
            }
            _ => None,
        })
        .expect("the trait's checked node");
    assert!(methods[0].default.is_some(), "`d` holds its member");
    assert_eq!(methods[0].symbol, checked.trait_members()[0].symbol);
    let signature = &methods[0].signature;
    assert!(
        signature.receiver.is_none(),
        "the member's receiver is its trait's `Self`, no custom receiver"
    );
    assert!(
        signature
            .parameters
            .iter()
            .all(|decl| decl.name() != "_Self"),
        "`_Self` is its trait's binder, not the member's: {:?}",
        signature.parameters
    );
    assert_eq!(
        methods[1].signature.result,
        Some(Ty::int()),
        "a requirement holds its checked signature, as upstream's trait declares its function type"
    );
    assert!(methods[1].default.is_none(), "`r` declares no default");
    // The literal `7` returns materialized to the declared `Int`.
    let int_literal = |value| {
        checked
            .expression(value)
            .and_then(|node| match node.op {
                CheckedOp::Implicit {
                    op: ImplicitOp::Materialize { .. },
                    operand,
                } => checked.expression(operand),
                _ => Some(node),
            })
            .is_some_and(|node| {
                node.ty
                    .as_ref()
                    .is_some_and(|ty| ty.kind().is_int_literal())
            })
    };
    let returns = tables
        .statements
        .iter()
        .filter(|statement| {
            matches!(statement.op, CheckedStmtOp::Return(Some(value)) if int_literal(value))
        })
        .count();
    assert_eq!(returns, 1, "the program holds the default's return once");
}

#[test]
fn generic_def_runs_for_two_types() {
    let compiler = Compiler::default();
    let program = compiler
        .compile_unlinked(TEMPLATE_TWO_TYPES)
        .expect("compile");
    let execution = compiler.execute(&program).expect("execute");
    assert_eq!(execution.output, "7\n7\n");
}

#[test]
fn generic_def_declares_no_clone() {
    // The checked program declares the generic `def` alone: both calls run
    // its MIR, and its own `return 7` is the one checked occurrence,
    // keeping its literal type and materialization.
    let program = Compiler::default()
        .compile_unlinked(TEMPLATE_TWO_TYPES)
        .expect("compile");
    assert!(
        clone_return_values(&program, "tag").is_empty(),
        "no clone of `tag` is declared"
    );
    let tables = program.checked().tables();
    let tag = tables
        .roots()
        .iter()
        .filter_map(|root| tables.statement(*root))
        .find(|statement| matches!(&statement.op, CheckedStmtOp::Def(def) if def.name == "tag"))
        .expect("the template's checked node");
    let mut returned = Vec::new();
    tables.walk(&[tag.id], &mut |walked| {
        if let Walked::Statement(statement) = walked
            && let CheckedStmtOp::Return(Some(value)) = statement.op
        {
            returned.push(value);
        }
        WalkResult::Advance
    });
    assert_eq!(
        returned.len(),
        1,
        "one checked node for the template's return"
    );
    let ids = returned;
    let node = program.checked().expression(ids[0]).expect("checked node");
    let CheckedOp::Implicit {
        op: ImplicitOp::Materialize { target, .. },
        operand,
    } = &node.op
    else {
        panic!("the literal keeps its materialization: {:?}", node.op);
    };
    assert_eq!(*target, Ty::int());
    let literal = program
        .checked()
        .expression(*operand)
        .expect("literal node");
    assert_eq!(
        literal.ty.as_ref().map(ToString::to_string).as_deref(),
        Some("IntLiteral[7]")
    );
}

fn run_source(source: &str) -> String {
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    compiler.execute(&program).expect("execute").output
}

#[test]
fn template_overload_binding_keeps_the_symbolic_choice() {
    // The pinned Mojo binds `pick(x)` once, while it checks `outer` with `T`
    // symbolic: the generic overload is the only candidate a `T` argument
    // fits, and both calls run that binding, with nothing ranking the set
    // again to pick `pick(x: Int)`.
    let generic_last = "def pick(x: Int) -> Int:\n    return 1\n\ndef pick[T: Copyable](x: T) -> Int:\n    return 2\n\ndef outer[T: Copyable](x: T) -> Int:\n    return pick(x)\n\ndef main():\n    print(outer(3))\n    print(outer(True))\n    print(pick(5))\n";
    assert_eq!(run_source(generic_last), "2\n2\n1\n");

    let generic_first = "def pick[T: Copyable](x: T) -> Int:\n    return 2\n\ndef pick(x: Int) -> Int:\n    return 1\n\ndef outer[T: Copyable](x: T) -> Int:\n    return pick(x)\n\ndef main():\n    print(outer[Int](3))\n    print(outer[Bool](True))\n    print(outer(4))\n    print(pick(5))\n";
    assert_eq!(run_source(generic_first), "2\n2\n2\n1\n");
}

#[test]
fn template_method_keeps_the_symbolic_choice() {
    // A struct method's call of a module-scope overload set on a value of the
    // struct's parameter type is bound once, as the pinned Mojo binds it:
    // the `Int` instance inherits the generic overload.
    assert_entry_output(
        include_str!("../assets/ok/template_overload_binding_method.mojo"),
        "2 2 2 2 1\n",
    );
}

#[test]
fn generic_def_calling_a_generic_def_runs() {
    // `outer`'s call of `helper` is bound with `T` symbolic; the elaborator
    // instantiates both bodies per call.
    let source = "def helper[T: Copyable](x: T) -> Int:\n    return 5\n\ndef outer[T: Copyable](x: T) -> Int:\n    return helper(x)\n\ndef main():\n    print(outer(3))\n    print(outer(True))\n";
    assert_eq!(run_source(source), "5\n5\n");
}

#[test]
fn template_bounded_len_realizes_per_instance() {
    // `len(x)` is proved once through `T: Sized`; each call takes the
    // concrete witness and the read-in-place fact the built-in records for
    // a nominal struct.
    let source = "def is_empty[T: Sized](x: T) -> Bool:\n    return len(x) == 0\n\nstruct Bag(Sized):\n    var items: List[Int]\n\n    def __init__(out self):\n        self.items = List[Int]()\n\n    def __len__(self) -> Int:\n        return len(self.items)\n\ndef main():\n    var xs: List[Int] = [1, 2, 3]\n    print(is_empty(xs))\n    var b: Bag = Bag()\n    print(is_empty(b))\n";
    assert_eq!(run_source(source), "False\nTrue\n");
}

#[test]
fn template_two_arms_are_selected_per_instance() {
    // The one check judges both arms with `flag` symbolic, and the
    // elaborator selects each instance's arm.
    let source = "def choose[flag: Bool]() -> Int:\n    comptime if flag:\n        return 11\n    else:\n        return 22\n\ndef main():\n    print(choose[True]())\n    print(choose[False]())\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "11\n22\n"
    );

    // An invalid untaken arm is rejected from the template, before any
    // instance exists, even when nothing instantiates it.
    let invalid = "def choose[flag: Bool]() -> Int:\n    comptime if flag:\n        return 11\n    else:\n        return \"twenty-two\"\n\ndef main():\n    print(1)\n";
    assert!(matches!(
        compiler.compile_unlinked(invalid),
        Err(CompilerError::Type(_))
    ));
}

#[test]
fn template_rebind_and_where_are_instance_obligations() {
    let rebind = |argument: &str| {
        format!(
            "def as_int[T: Copyable](x: T) -> Int:\n    return rebind[Int](x)\n\ndef main():\n    print(as_int({argument}))\n"
        )
    };
    assert_eq!(run_source(&rebind("3")), "3\n");
    // A false assertion fails the instantiation that reaches it, as at the
    // pin, in the rebind's own words, never a permissive fallback.
    let compiler = Compiler::default();
    let program = compiler
        .compile_unlinked(&rebind("True"))
        .expect("the template checks");
    let error = compiler
        .execute(&program)
        .expect_err("a false rebind assertion rejects");
    assert!(
        matches!(error, CompilerError::Elaborate(_))
            && error
                .to_string()
                .contains("rebind input type 'Bool' does not match result type 'Int'"),
        "{error}"
    );

    let constrained = |argument: &str| {
        format!(
            "def small[n: Int]() -> Int where (n < 4, \"n must stay below four\"):\n    comptime if n == 0:\n        return 100\n    else:\n        return 200\n\ndef main():\n    print(small[{argument}]())\n"
        )
    };
    assert_eq!(run_source(&constrained("3")), "200\n");
    let error = Compiler::default()
        .compile_unlinked(&constrained("7"))
        .expect_err("a violated where clause rejects");
    assert!(
        matches!(
            error,
            CompilerError::Type(mojito::TypeError::BadCall { .. })
        ) && error.to_string().contains("n must stay below four"),
        "a sourced constraint failure at the call, not a clone body type error: {error}"
    );
}

#[test]
fn template_loop_is_unrolled_per_instance() {
    // A `comptime for` over a value parameter, with a `comptime if` on its
    // index, stays in the body to MIR: the elaborator unrolls it per trip
    // count, and every copy updates that instance's own `sum`.
    let source = "def total[n: Int]() -> Int:\n    var sum = 0\n    comptime for i in range(n):\n        comptime if i == 1:\n            sum += 10\n        else:\n            sum += 1\n    return sum\n\ndef main():\n    print(total[0]())\n    print(total[1]())\n    print(total[3]())\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "0\n1\n12\n"
    );
}

#[test]
fn template_pack_instances_are_unrolled_per_call() {
    // A pack-keyed `def` is checked once at the dependent element `Ts[i]`;
    // the elaborator unrolls each instance's loop.
    let source = "def show[*Ts: Writable](*values: *Ts):\n    comptime for i in range(values.__len__()):\n        print(values[i])\n\ndef main():\n    show(1, \"two\", 3.5)\n    show(True)\n    show()\n";
    let expected = "1\ntwo\n3.5\nTrue\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        expected
    );
}

#[test]
fn pack_keyed_method_runs_per_call() {
    // A method keyed on a type pack of its own, on a plain struct and on a
    // generic struct's instance, is instantiated per call: the forwarded
    // pack binds the callee's.
    let source = "struct Box[T: Writable & Copyable & Deinitable]:\n    var v: Self.T\n\n    def __init__(out self, v: Self.T):\n        self.v = v.copy()\n\n    def show[*Ts: Writable](self, *a: *Ts):\n        print(self.v, Ts.length)\n        comptime for i in range(Ts.length):\n            print(a[i])\n\nstruct Sink:\n    def __init__(out self):\n        pass\n\n    def take[*Ts: Writable](self, *a: *Ts):\n        comptime for i in range(a.__len__()):\n            print(a[i])\n\n    def relay[*Ts: Writable](self, *a: *Ts):\n        self.take(*a)\n\ndef main():\n    Box[Int](5).show(1, \"x\")\n    Sink().relay(2, \"two\")\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "5 2\n1\nx\n2\ntwo\n"
    );
}

#[test]
fn template_folded_values_run_per_instance() {
    // A loop variable and a value parameter read as runtime values fold to
    // each instance's literal.
    let source = "def bump(x: Int) -> Int:\n    return x + 1\n\ndef mixed[n: Int]() -> Int:\n    var acc = n\n    comptime for i in range(n):\n        acc = acc * 2 + i\n        acc += bump(i)\n    comptime if n > 2:\n        return acc\n    return n\n\ndef main():\n    print(mixed[0]())\n    print(mixed[3]())\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "0\n39\n"
    );
}

#[test]
fn template_folded_arithmetic_runs_per_instance() {
    // Over folded values and literals alone an operator folds too: the
    // outermost one is an `IntLiteral` materialized to the body's `Int`,
    // and each operand below it a literal typed as one and nothing else.
    let source = "def nested[n: Int, m: Int]() -> Int:\n    var sum = 0\n    comptime for i in range(n):\n        comptime for j in range(m):\n            sum += i * 10 + j\n    sum += -n\n    return sum\n\ndef main():\n    print(nested[2, 3]())\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(compiler.execute(&program).expect("execute").output, "34\n");
    // Division over the `Int` index truncates as `pop.div` does, `~` is
    // the index's `Int`, and a comparison is a `Bool`.
    let folding = "def halves[n: Int]() -> Int:\n    var acc = 0\n    comptime for i in range(n):\n        acc += i / 2\n        print(~i, i < 2)\n    return acc\n\ndef main():\n    print(halves[4]())\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(folding).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "-1 True\n-2 True\n-3 False\n-4 False\n2\n"
    );
}

#[test]
fn template_keyed_runtime_while_runs_per_instance() {
    // A runtime `while` in a keyed body, over an `Int` local after a
    // `comptime for`, inside a
    // `comptime for` with `break` and `continue`, and under a `comptime if`
    // arm: each unrolled copy keeps its own loop.
    let compiler = Compiler::default();
    let program = compile_entry(
        &compiler,
        include_str!("../assets/ok/template_keyed_runtime_while.mojo"),
    );
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "20 2\n16 1\n13 0\n"
    );
}

#[test]
fn template_keyed_runtime_if_runs_per_instance() {
    // A runtime `if` in a keyed body, inside a `comptime for`, under a
    // `comptime if` arm, and after the loop: each unrolled copy keeps its own
    // `if`.
    let compiler = Compiler::default();
    let program = compile_entry(
        &compiler,
        include_str!("../assets/ok/template_keyed_runtime_if.mojo"),
    );
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "15 2\n4 1\n2\n4\n6 0\n"
    );
}

#[test]
fn template_def_var_parameter_runs() {
    // A surviving trait-bound `def` taking a `var` parameter: consumed through
    // a named destructor, transferred into a local, and the bundled
    // `dealloc`, whose leaked pointer is freed as an untracked pointer local.
    let compiler = Compiler::default();
    let program = compile_entry(
        &compiler,
        include_str!("../assets/ok/template_def_var_parameter.mojo"),
    );
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "1 2\n5 6\n2 1\n"
    );
}

#[test]
fn template_def_builds_hasher_runs() {
    // A surviving trait-bound `def` that constructs a struct and hands its
    // parameter to the struct's method taking an existential `Some[Trait]`,
    // as `hash_seeded` builds an `AHasher` and feeds it `value`, whether the
    // binder's bound names the existential's or only refines it.
    let source = "from std.hash._ahash import U256, AHasher\n\ncomptime Z = AHasher[U256(0)]\n\ndef build_only[T: Hashable](value: T, seed: U256) -> UInt64:\n    var hasher = Z(seed)\n    return hasher^.finish()\n\ndef update_only[T: Hashable](value: T, var hasher: Z) -> UInt64:\n    hasher.update(value)\n    return hasher^.finish()\n\ndef full[T: Hashable](value: T, seed: U256) -> UInt64:\n    var hasher = Z(seed)\n    hasher.update(value)\n    return hasher^.finish()\n\ntrait Named:\n    def name(self) -> Int:\n        ...\n\n\ntrait Titled(Named):\n    def title(self) -> Int:\n        ...\n\n\n@fieldwise_init\nstruct P(Titled):\n    var n: Int\n\n    def name(self) -> Int:\n        return self.n\n\n    def title(self) -> Int:\n        return self.n * 2\n\n\n@fieldwise_init\nstruct Sink:\n    var total: Int\n\n    def take(mut self, value: Some[Named]):\n        self.total += value.name()\n\n    def read(self) -> Int:\n        return self.total\n\n\ndef plain[T: Named](value: T) -> Int:\n    var sink = Sink(1)\n    sink.take(value)\n    return sink.read()\n\n\ndef refined[T: Titled](value: T) -> Int:\n    var sink = Sink(1)\n    sink.take(value)\n    return sink.read()\n\n\ndef main():\n    print(build_only(Int(1), U256(1, 2, 3, 4)))\n    print(update_only(Int(1), Z(U256(1, 2, 3, 4))))\n    print(full(Int(1), U256(1, 2, 3, 4)))\n    print(full(String(\"hi\"), U256(1, 2, 3, 4)))\n    print(plain(P(3)), refined(P(4)))\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "3797827051053374179\n12108717972610326012\n12108717972610326012\n2602545273972113607\n4 5\n"
    );
}

#[test]
fn template_value_keyed_def_runs_per_instance() {
    // A `def` keyed on a type and a value, with no compile-time control
    // flow, is checked once with both symbolic; each instance reads the
    // value as the literal it folds to.
    let source = "def bump(x: Int) -> Int:\n    return x + 1\n\ndef scaled[T: ImplicitlyCopyable & Deinitable, n: Int](x: T, base: Int) -> Int:\n    var kept = x\n    var acc = base * n\n    acc += bump(n)\n    acc += n * 10 + 1\n    return acc\n\ndef main():\n    print(scaled[Int, 3](7, 2), scaled[String, 1](\"s\", 5))\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "41 18\n"
    );
}

#[test]
fn template_print_statement_runs_per_instance() {
    // A `print` statement in a runtime `def` or a method selects no callee;
    // the value-keyed `shown`, `plain`, and `Box.report` run per instance.
    let source = "def shown[T: ImplicitlyCopyable & Deinitable, n: Int](x: T, base: Int) -> Int:\n    var kept = x\n    print(n, base)\n    return base * n\n\ndef plain[T: ImplicitlyCopyable & Deinitable](x: T, v: Int) -> Int:\n    var kept = x\n    if v > 2:\n        print(\"big\", v)\n    return v\n\nstruct Box[T: ImplicitlyCopyable & Deinitable](Movable):\n    var item: Self.T\n    var count: Int\n\n    def __init__(out self, var item: Self.T, count: Int):\n        self.item = item\n        self.count = count\n\n    def report(self, extra: Int) -> Int:\n        print(\"count\", self.count, extra)\n        return self.count + extra\n\ndef main():\n    print(shown[Int, 3](7, 2), shown[String, 1](\"s\", 5))\n    print(plain[Int](1, 3), plain[String](\"s\", 1))\n    var a = Box[Int](1, 4)\n    var b = Box[String](\"x\", 9)\n    print(a.report(2), b.report(3))\n";
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            source,
            std::path::Path::new("/tmp/mojito_template_print_statement.mojo"),
        )
        .expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "3 2\n1 5\n6 5\nbig 3\n3 1\ncount 4 2\ncount 9 3\n6 12\n"
    );
}

#[test]
fn template_print_whole_value_runs_per_instance() {
    // A `print` of a whole value reads it where it lies and selects no
    // callee; `echo` and `Box.report` run per instance.
    let source = "def echo[T: Writable & ImplicitlyCopyable & Deinitable](x: T, s: String) -> Int:\n    var kept = x\n    print(x, s)\n    print(\"kept\", kept, 3)\n    return 1\n\n\nstruct Box[T: Writable & ImplicitlyCopyable & Deinitable](Movable):\n    var item: Self.T\n    var count: Int\n\n    def __init__(out self, var item: Self.T, count: Int):\n        self.item = item\n        self.count = count\n\n    def report(self, extra: String) -> Int:\n        print(\"item\", self.item, extra)\n        return self.count\n\n\ndef main():\n    print(echo[Int](7, \"a\"), echo[String](\"s\", \"b\"))\n    var a = Box[Int](1, 4)\n    var b = Box[String](\"x\", 9)\n    print(a.report(\"p\"), b.report(\"q\"))\n";
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            source,
            std::path::Path::new("/tmp/mojito_template_print_whole_value.mojo"),
        )
        .expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "7 a\nkept 7 3\ns b\nkept s 3\n1 1\nitem 1 p\nitem x q\n4 9\n"
    );
}

#[test]
fn template_pack_element_construction_runs() {
    // A pack element's default construction handed to `print` or bound to a
    // local is checked once with the pack symbolic; the elaborator unrolls
    // each instance's loop and constructs the element the index names.
    let source = "struct Row[*Ts: Movable & Writable & Deinitable](Movable):\n    var width: Int\n\n    def __init__(out self):\n        self.width = 3\n\n    def defaults(self) where conforms_to(Self.Ts.values, Defaultable):\n        comptime for i in range(len(Self.Ts)):\n            print(Self.Ts[i]())\n\n    def locals(self) where conforms_to(Self.Ts.values, Defaultable):\n        comptime for i in range(len(Self.Ts)):\n            var value = Self.Ts[i]()\n            print(value, self.width)\n\n\ndef build[*Ts: Movable & Defaultable & Writable & Deinitable]():\n    comptime for i in range(len(Ts)):\n        var value = Ts[i]()\n        print(value)\n\n\ndef main():\n    var row = Row[Int, Float64, Bool]()\n    row.defaults()\n    row.locals()\n    build[Int, Optional[Int], Tuple[Int, Bool]]()\n    var shared = Row[Int, Int, Bool]()\n    shared.defaults()\n    shared.locals()\n    build[Bool, Int, Bool]()\n";
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            source,
            std::path::Path::new("/tmp/mojito_template_pack_element_construction.mojo"),
        )
        .expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "0\n0.0\nFalse\n0 3\n0.0 3\nFalse 3\n0\nNone\n(0, False)\n0\n0\nFalse\n0 3\n0 3\nFalse 3\nFalse\n0\nFalse\n"
    );
}

#[test]
fn template_def_string_builtins_run_per_instance() {
    // `repr` and `_unqualified_type_name[T]()` in a runtime `def` select no
    // callee, and each instance renders the type name from its own
    // substituted type.
    let source = "from std.reflection.type_info import _unqualified_type_name\n\ndef shown[T: Writable & ImplicitlyCopyable & Deinitable](x: T) -> Int:\n    var kept = x\n    var r = repr(kept)\n    print(r, _unqualified_type_name[T]())\n    return 1\n\ndef main():\n    print(shown[Int](7), shown[String](\"s\"))\n";
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            source,
            std::path::Path::new("/tmp/mojito_template_def_string_builtins.mojo"),
        )
        .expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "Int(7) SIMD[DType.int, 1]\n's' String\n1 1\n"
    );
}

#[test]
fn template_value_shaped_construction_runs_per_instance() {
    // A keyed `def` constructing a `SIMD` whose dtype or width names its own
    // value binder records no dimensions in its template; each instance's
    // are its substituted construction type's.
    let source = "def both[dt: DType, w: Int](v: Int) -> Int:\n    var acc = v\n    comptime if dt.is_integral():\n        var lanes = SIMD[dt, w](v)\n        acc += len(lanes) * 10\n    else:\n        var one = Scalar[dt](v)\n        acc += len(one)\n    return acc\n\ndef main():\n    print(both[DType.int16, 4](2), both[DType.float32, 2](9))\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "42 10\n"
    );
}

#[test]
fn template_value_shaped_operations_run_per_instance() {
    // A keyed `def` applying operators, reductions, casts, and conversions
    // to a value-shaped construction's value is checked once; a
    // reinterpretation narrower than an instance's lane is rejected when the
    // elaborator closes that lane.
    let source = "def sum_lanes[w: Int](v: Int) -> Int:\n    var lanes = SIMD[DType.int64, w](v)\n    var twice = lanes + lanes * 3\n    var wide = twice.cast[DType.int32]()\n    return Int(twice.reduce_add()) + Int(wide.reduce_max()) + wide.length\n\ndef scale[dt: DType](v: Int) -> Int:\n    var one = Scalar[dt](v)\n    var two = one * one - one\n    return Int(two) + Int(one.to_bits[DType.uint16]())\n\ndef main():\n    print(sum_lanes[4](2), sum_lanes[2](9), scale[DType.int16](3), scale[DType.uint8](4))\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "44 110 9 16\n"
    );
    let narrower = "def scale[dt: DType](v: Int) -> Int:\n    var one = Scalar[dt](v)\n    return Int(one.to_bits[DType.uint16]())\n\ndef main():\n    print(scale[DType.int64](4))\n";
    // The check accepts `scale` with `dt` symbolic; the elaborator decides
    // the constraint once the instance closes its source lane.
    let compiler = Compiler::default();
    let program = compiler
        .compile_unlinked(narrower)
        .expect("the template checks");
    let error = compiler
        .execute(&program)
        .expect_err("a narrower reinterpretation is rejected");
    assert!(
        error
            .to_string()
            .contains("at least as wide as the source type"),
        "{error}"
    );
}

#[test]
fn template_value_shaped_lane_copy_runs_per_instance() {
    // A lane of a value-shaped vector bound to a local copies a place; each
    // instance re-proves the copy at its own lane type.
    let source = "def first_lanes[dt: DType](v: Int) -> Int:\n    var lanes = SIMD[dt, 4](v)\n    var first = lanes[0]\n    var last = lanes[3]\n    first += last\n    return Int(first) + Int(lanes[1])\n\ndef widest[w: Int](v: Int) -> Int:\n    var lanes = SIMD[DType.int32, w](v)\n    var first = lanes[0]\n    return Int(first) * w\n\ndef main():\n    print(first_lanes[DType.int16](3), first_lanes[DType.float32](2), first_lanes[DType.int64](4), first_lanes[DType.float64](1), widest[4](5), widest[2](7))\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "9 6 12 3 20 14\n"
    );
}

#[test]
fn template_struct_lane_members_run_per_instance() {
    // A member of a `DType`-keyed struct, a generator, converts, builds,
    // and combines values of the symbolic lane with
    // literals, and runs at a vector lane and at the native `Int` and
    // `Float64` lanes, where each literal beside a lane value materializes
    // at the native scalar.
    let source = "struct Lane[dtype: DType](Copyable, ImplicitlyCopyable, Movable):\n    var pos: Scalar[Self.dtype]\n\n    def __init__(out self, pos: Scalar[Self.dtype]):\n        var first = pos\n        if Int(first) < 0:\n            first = 0\n        self.pos = first\n\n    def bump(mut self):\n        self.pos += 1\n\n    def twice(self) -> Scalar[Self.dtype]:\n        return 2 * self.pos - 1\n\n    def at(self, idx: Int) -> Scalar[Self.dtype]:\n        return self.pos + Scalar[Self.dtype](idx)\n\ndef main():\n    var a = Lane[DType.int](3)\n    var b = Lane[DType.int16](-4)\n    var c = Lane[DType.float64](5)\n    a.bump()\n    b.bump()\n    c.bump()\n    print(a.twice(), b.at(2), c.twice(), c.at(1))\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "7 3 11.0 7.0\n"
    );
}

#[test]
fn float_lane_methods_run_per_lane() {
    // `__ceil__` and `fma` on values of a struct's symbolic lane — the
    // bundled float range's and a user struct's — run from the template at
    // a sized float lane and at the native `Float64`, whose `fma` borrows
    // its place arguments and reads its temporary ones.
    let source = "struct R[dtype: DType](Copyable, ImplicitlyCopyable, Movable):\n    var start: Scalar[Self.dtype]\n    var step: Scalar[Self.dtype]\n\n    def __init__(out self, start: Scalar[Self.dtype], step: Scalar[Self.dtype]):\n        self.start = start\n        self.step = step\n\n    def at(self, idx: Int) -> Scalar[Self.dtype]:\n        return Scalar[Self.dtype](idx).fma(self.step, self.start)\n\n    def far(self, idx: Int) -> Scalar[Self.dtype]:\n        return Scalar[Self.dtype](idx).fma(self.step * self.step, self.start + self.step)\n\n    def up(self) -> Scalar[Self.dtype]:\n        return (self.start / self.step).__ceil__()\n\ndef main():\n    var a = R[DType.float32](1.5, 2.0)\n    var b = R[DType.float64](1.5, 2.0)\n    print(a.at(2), a.up(), b.at(2), b.up())\n    print(a.far(2), b.far(2))\n    for x in range(Float64(0.5), Float64(1.5), Float64(0.5)):\n        print(x)\n    for y in range(Float32(1.0), Float32(0.0), Float32(-0.5)):\n        print(y)\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "5.5 1.0 5.5 1.0\n11.5 11.5\n0.5\n1.0\n1.0\n0.5\n"
    );
}

#[test]
fn lane_comparisons_run_per_lane() {
    // A comparison between values of a symbolic lane, as a condition or
    // through `Bool(...)`, runs at a sized lane, whose mask a condition
    // tests through `__bool__`, and at a native `Int` or `Float64`, which
    // compares to a plain `Bool`. Bound to a local, the mask and each read
    // of it are re-typed alike, and an integer literal operand materializes
    // at a native lane.
    let source = "struct W[dtype: DType](Copyable, ImplicitlyCopyable, Movable):\n    var pos: Scalar[Self.dtype]\n\n    def __init__(out self, pos: Scalar[Self.dtype]):\n        self.pos = pos\n\n    def below(self, limit: Int) -> Bool:\n        return Bool(self.pos < Scalar[Self.dtype](limit))\n\n    def clamp(self, limit: Int) -> Scalar[Self.dtype]:\n        if self.pos < Scalar[Self.dtype](limit):\n            return self.pos\n        return Scalar[Self.dtype](limit)\n\n    def same(self, other: Scalar[Self.dtype]) -> Bool:\n        var m = self.pos == other\n        return Bool(m)\n\n    def positive(self) -> Int:\n        var neg = self.pos < 0\n        if neg:\n            return -1\n        if self.pos == 0:\n            return 0\n        return 1\n\ndef sign[dt: DType](x: Scalar[dt], y: Scalar[dt]) -> Int:\n    var gt = x > y\n    if gt:\n        return 1\n    elif x != y:\n        return -1\n    return 0\n\ndef main():\n    var a = W[DType.int](3)\n    var b = W[DType.float64](3.5)\n    var c = W[DType.int32](7)\n    print(a.below(5), b.below(2), c.below(9))\n    print(a.clamp(2), b.clamp(9), c.clamp(4))\n    print(a.same(3), b.same(3.5), c.same(1))\n    print(a.positive(), W[DType.float64](-2.5).positive(), W[DType.int32](0).positive())\n    print(sign(Int(1), Int(4)), sign(Float32(3), Float32(2)), sign(UInt16(2), UInt16(2)))\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "True False True\n2 3.5 4\nTrue True False\n1 -1 0\n-1 1 0\n"
    );
}

#[test]
fn float_lane_literals_run_per_lane() {
    // A float literal beside a value of a symbolic lane — an operand, a
    // comparison's operand, or an augmented assignment's value — runs from
    // the template at a sized float lane and at the native `Float64`, where
    // it materializes.
    let source = "struct W[dtype: DType](Copyable, ImplicitlyCopyable, Movable):\n    var pos: Scalar[Self.dtype]\n\n    def __init__(out self, pos: Scalar[Self.dtype]):\n        self.pos = pos\n\n    def half(self) -> Scalar[Self.dtype]:\n        return self.pos * 0.5\n\n    def small(self) -> Bool:\n        if self.pos < 0.5:\n            return True\n        return False\n\n    def big(self) -> Bool:\n        return Bool(self.pos >= 1.5)\n\n    def nudge(mut self):\n        self.pos += 0.25\n\n\ndef main():\n    var a = W[DType.float64](3.0)\n    var b = W[DType.float32](0.25)\n    a.nudge()\n    b.nudge()\n    print(a.half(), a.small(), a.big(), b.half(), b.small(), b.big())\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "1.625 False True 0.25 False False\n"
    );
}

#[test]
fn spread_pack_initializer_runs() {
    // `self.storage = Tuple(*args^)` in a user variadic struct's
    // initializer: the struct is a generator, as at the pin.
    let source = include_str!("../assets/ok/template_method_variadic_struct.mojo");
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "3 2 4\n6\n"
    );
}

#[test]
fn tstring_runs_from_its_generator() {
    // `TString` is a struct generator, as at the pin: a t-string, nested
    // or interpolating a generic value, runs from the template of
    // `std/format/tstring.mojo`, and no specialization is minted for it.
    for (source, expected) in [
        (include_str!("../assets/ok/tstring_lazy.mojo"), "x=1\n2\n"),
        (
            include_str!("../assets/ok/tstring_generic_interpolation.mojo"),
            "big=50 small=1\n",
        ),
        (
            include_str!("../assets/ok/tstring_forms.mojo"),
            "answer: 7!\nraw \\n 7\n\nv=7 3\nouter=inner=1|\nwrapped:kept=7;\npoint=Point(2, 5), sum=7\n",
        ),
    ] {
        let compiler = Compiler::default();
        let program = compile_entry(&compiler, source);
        assert_eq!(
            compiler.execute(&program).expect("execute").output,
            expected
        );
    }
}

#[test]
fn pack_accessor_runs() {
    // A user variadic struct's `__getitem__[i: Int]` over its `Tuple`
    // storage, copying the element out or returning a reference to it, is
    // instantiated per index by the elaborator.
    let source = include_str!("../assets/ok/template_method_pack_accessor.mojo");
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "1 a\nTrue 2\n7 b\n"
    );
}

#[test]
fn unavailable_member_stub_runs() {
    // A member whose availability clause folds false is a trap stub; a
    // tuple over an element without the comparisons still constructs and
    // reads.
    let source = "struct Opaque(Copyable, Movable):\n    var n: Int\n\n    def __init__(out self, n: Int):\n        self.n = n\n\ndef main():\n    var a = (1, Opaque(2))\n    var b = (String(\"s\"), Opaque(3))\n    print(a[1].n + b[1].n)\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(compiler.execute(&program).expect("execute").output, "5\n");
}

#[test]
fn simd_wildcard_member_runs_per_vector_type() {
    // `AHasher[key]._update_with_simd(mut self, new_data: SIMD[_, _])` is a
    // generator over its inferred dtype and width: each key's instance
    // keeps the member with its own binders, which the elaborator
    // instantiates per hashed vector type.
    let source = "from std.hash._ahash import AHasher, U256\n\ndef main():\n    var a = AHasher[U256(1, 2, 3, 4)]()\n    a.update(Int(7))\n    var b = AHasher[U256(5, 6, 7, 8)]()\n    b.update(Int(7))\n    print(a^.finish() == b^.finish())\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "False\n"
    );
}

#[test]
fn hash_leaf_instantiates_the_hasher_template_per_vector_type() {
    // A `hash` in a lane-keyed `def` reaches the default hasher's
    // `_update_with_simd` through `SIMD.__hash__`'s ordinary call at each
    // instance's vector type: the elaborator instantiates the one template
    // there, a four-lane leaf included, keyed by the vector type alone
    // since the member reads no hasher parameter, and mints no clone above
    // MIR.
    let source = "def h[dt: DType, n: Int](v: SIMD[dt, n]) -> UInt64:\n    return hash(v)\n\ndef main():\n    print(h[DType.int32, 4](SIMD[DType.int32, 4](1, 2, 3, 4)))\n    print(h[DType.uint8, 1](UInt8(5)))\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "11760906910753778828\n649810281545677513\n"
    );
    assert!(
        program
            .mir()
            .functions
            .iter()
            .all(|(name, _)| !name.contains("._update_with_simd$") && !name.starts_with("h$")),
        "neither the def nor a hasher leaf is cloned above MIR"
    );
    let concrete = program.concrete_mir().expect("elaborate");
    let leaves: Vec<String> = concrete
        .program
        .functions
        .iter()
        .filter(|(name, _)| name.contains("AHasher") && name.contains("._update_with_simd$"))
        .filter_map(|(name, function)| {
            concrete
                .program
                .declarations
                .signature(name)
                .param_ty(1, function)
                .map(|ty| ty.to_string())
        })
        .collect();
    assert!(
        leaves.iter().any(|leaf| leaf == "SIMD[DType.int32, 4]"),
        "the four-lane leaf is an instance of the template: {leaves:?}"
    );
}

#[test]
fn struct_hasher_simd_update_runs_per_key() {
    // A method whose own `H: Hasher` a call binds to `AHasher` hands it
    // multi-lane vectors: the elaborator instantiates the struct's own
    // `update` and `_update_with_simd` per call, from one template.
    let source = "from std.hash import Hasher\nfrom std.hash._ahash import AHasher, U256\n\nstruct Tag(Hashable, Movable):\n    var value: Int\n\n    def __init__(out self, value: Int):\n        self.value = value\n\n    def __hash__[H: Hasher](self, mut hasher: H):\n        hasher._update_with_simd(SIMD[DType.int32, 4](1, 2, 3, 4))\n        hasher.update(SIMD[DType.uint8, 8](self.value))\n\ndef main():\n    var t = Tag(1)\n    var a = AHasher[U256(1, 2, 3, 4)]()\n    t.__hash__(a)\n    var b = AHasher[U256(5, 6, 7, 8)]()\n    t.__hash__(b)\n    var c = AHasher[U256(1, 2, 3, 4)]()\n    Tag(1).__hash__(c)\n    print(a^.finish() == c^.finish(), b^.finish() == 0)\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "True False\n"
    );
}

#[test]
fn struct_hasher_field_update_runs_per_key() {
    // A method whose own `H: Hasher` a call binds to `AHasher` hands it a
    // field of `self` and a field of a field: each is borrowed where it
    // lies, apart from the hasher, at both keys.
    let source = "from std.hash import Hasher\nfrom std.hash._ahash import AHasher, U256\n\n\n@fieldwise_init\nstruct Inner(Copyable, Movable):\n    var lanes: SIMD[DType.uint8, 4]\n\n\nstruct Tag(Hashable, Movable):\n    var value: Int\n    var inner: Inner\n\n    def __init__(out self, value: Int):\n        self.value = value\n        self.inner = Inner(SIMD[DType.uint8, 4](1, 2, 3, 4))\n\n    def __hash__[H: Hasher](self, mut hasher: H):\n        hasher.update(self.value)\n        hasher._update_with_simd(self.inner.lanes)\n\n\ndef main():\n    var t = Tag(1)\n    var a = AHasher[U256(1, 2, 3, 4)]()\n    t.__hash__(a)\n    var b = AHasher[U256(5, 6, 7, 8)]()\n    t.__hash__(b)\n    var c = AHasher[U256(1, 2, 3, 4)]()\n    Tag(1).__hash__(c)\n    print(a^.finish() == c^.finish(), b^.finish() == 0)\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "True False\n"
    );
}

#[test]
fn tuple_default_initializer_runs() {
    // `Tuple`'s `__init__(out self)` is upstream's: it marks `self.storage`
    // initialized and writes each element through `Pointer(to=self[i])` from
    // the initializer list `{}`, which the element's own default
    // construction stands for, at every Defaultable instance.
    let source = "def main():\n    var t = Tuple[Int, Optional[Int]]()\n    var u = Tuple[UInt64, Bool, Float64]()\n    var n = Tuple[String, Tuple[Int, Bool]]()\n    print(t[0], t[1] is None, u[0], u[1], u[2], n[0], n[1][0], n[1][1])\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "0 True 0 False 0.0  0 False\n"
    );
}

#[test]
fn unavailable_initializer_is_rejected() {
    // A constructor whose availability clause fails for the constructed
    // type is no candidate: the call reports the clause, on a plain generic
    // struct and on a `Tuple` over an element that is not `Defaultable`.
    for source in [
        "struct Plain(Movable):\n    var x: Int\n\n    def __init__(out self, x: Int):\n        self.x = x\n\n\nstruct Box[T: Movable](Movable):\n    var n: Int\n\n    def __init__(out self) where conforms_to(Self.T, Defaultable):\n        self.n = 1\n\n    def __init__(out self, n: Int):\n        self.n = n\n\n\ndef main():\n    var b = Box[Plain]()\n    print(b.n)\n",
        "struct Plain(Movable):\n    var x: Int\n\n    def __init__(out self, x: Int):\n        self.x = x\n\n\ndef main():\n    var t = Tuple[Plain, Int]()\n    print(len(t))\n",
    ] {
        let error = Compiler::default()
            .compile_source(source, std::path::Path::new("unavailable_initializer.mojo"))
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(
            error.contains("Defaultable"),
            "the call reports the failed clause: {error}"
        );
    }
}

#[test]
fn tuple_teardowns_are_unrolled_per_instance() {
    // `Tuple.consume_elements` and `deinit_with` take a compile-time
    // callable binder and move each element out through a pointer in a
    // `comptime for` the body keeps to MIR: the elaborator unrolls it per
    // instance.
    let source = "def main():\n    var pair = (String(\"b\"), 1)\n    var words = (String(\"x\"), String(\"y\"), String(\"z\"))\n    print(pair[0], words[2])\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(compiler.execute(&program).expect("execute").output, "b z\n");
}

#[test]
fn tuple_over_erased_views_runs() {
    // `split_at_grapheme` returns `Tuple[StringSpan, StringSpan]`, whose
    // element origins erase from the instance: it runs as a tuple of
    // plain-data elements does, the `rebind`-keyed `__contains__` and the
    // comparison members among them.
    let source = "def main():\n    var text = String(\"h\u{e9}llo\")\n    var parts = text.split_at_grapheme(2)\n    print(parts[0], parts[1], len(parts))\n    var again = text.split_at_grapheme(2)\n    print(parts == again, parts != again)\n    print(parts)\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "h\u{e9} llo 2\nTrue False\n(h\u{e9}, llo)\n"
    );
}

#[test]
fn reference_result_read_in_method_runs() {
    // A method reads a value through a free call returning
    // `ref[origin_of(a, b)] T` and stores it into `self`: the call reads
    // through the reference as upstream does, so the local owns a copy and
    // the store's frame effect has a union source, at every instance.
    let source = "def pick[T: Copyable](ref a: T, ref b: T, first: Bool) -> ref[origin_of(a, b)] T:\n    if first:\n        return a\n    return b\n\nstruct Holder[T: ImplicitlyCopyable & Deinitable](Movable):\n    var value: Self.T\n\n    def __init__(out self, var value: Self.T):\n        self.value = value^\n\n    def choose(mut self, a: Self.T, b: Self.T, first: Bool):\n        var r = pick(a, b, first)\n        self.value = r^\n\n    def copied(mut self, a: Self.T, b: Self.T, first: Bool):\n        self.value = pick(a, b, first).copy()\n\ndef main():\n    var h = Holder(0)\n    h.choose(1, 2, True)\n    print(h.value)\n    h.copied(3, 4, False)\n    var s = Holder(String(\"x\"))\n    s.choose(String(\"a\"), String(\"b\"), False)\n    print(h.value, s.value)\n    s.copied(String(\"c\"), String(\"d\"), True)\n    print(s.value)\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "1\n4 b\nc\n"
    );
}

#[test]
fn vector_keyed_struct_members_run() {
    // A struct keyed on a closed vector value, a generator as the bundled
    // `AHasher` is, reads `Self.key`, constructs through the vector
    // alias, copies a lane into a field, reads the module's integer
    // constants, and calls a module function over closed values; every
    // member runs at every key.
    let source = "comptime Pair = SIMD[DType.uint64, 2]\ncomptime MULTIPLE = 6364136223846793005\ncomptime ROT = 23\n\ndef _mix(lhs: UInt64, rhs: UInt64) -> UInt64:\n    return (lhs * rhs) ^ (lhs >> UInt64(32))\n\nstruct Mixer[key: Pair](Movable):\n    var state: UInt64\n    var extra: UInt64\n\n    def __init__(out self):\n        var keyed = Self.key ^ Pair(0x243F6A8885A308D3, 0x13198A2E03707344)\n        self.state = keyed[0]\n        self.extra = keyed[1]\n\n    def feed(mut self, value: UInt64):\n        self.state = _mix(value ^ self.state, UInt64(MULTIPLE))\n\n    def rotate(mut self):\n        var mixed = self.state + self.extra\n        self.state = (mixed << UInt64(ROT)) | (mixed >> UInt64(64 - ROT))\n\n    def finish(var self) -> UInt64:\n        return self.state ^ self.extra\n\ndef main():\n    var zero = Mixer[Pair(0)]()\n    zero.feed(UInt64(7))\n    zero.rotate()\n    print(zero^.finish())\n    var keyed = Mixer[Pair(3, 4)]()\n    keyed.feed(UInt64(7))\n    keyed.rotate()\n    print(keyed^.finish())\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "3689973725367583649\n8585631970048071827\n"
    );
}

#[test]
fn template_value_keyed_lane_def_runs_per_instance() {
    // A `DType`- or lane-keyed `def` with no compile-time control flow is
    // checked once; the elaborator closes the lane slots per call.
    let source = "def lane[dt: DType](v: Int) -> Int:\n    var one = Scalar[dt](v)\n    return len(one) + v\n\ndef wide[w: Int](v: Int) -> Int:\n    var lanes = SIMD[DType.int32, w](v)\n    return len(lanes)\n\ndef main():\n    print(lane[DType.int16](2), lane[DType.float32](9), wide[4](2))\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "3 10 4\n"
    );
}

#[test]
fn template_overloaded_lane_def_runs_per_instance() {
    // An overloaded `DType`-keyed `def` is checked once like a uniquely
    // named one: the checker selects the overload, and a call
    // selecting the lane member is left as written, beside a plain sibling
    // and beside a type-keyed sibling that materializes a reflected list.
    let source = "@fieldwise_init\nstruct P(Copyable):\n    var a: Int\n    var b: Int\n\ndef lane[dt: DType](a: Scalar[dt]) -> Int:\n    return 1\n\ndef lane(a: String) -> Int:\n    return 2\n\ndef kind[T: AnyType](a: Int) -> Int:\n    comptime names = reflect[T].field_names()\n    var all = materialize[names]()\n    return len(all) + a\n\ndef kind[dt: DType](a: Scalar[dt]) -> Int:\n    return 3\n\ndef kind(a: String) -> Int:\n    return 4\n\ndef main():\n    print(lane(Int32(1)), lane[DType.float64](2.0), lane(String(\"s\")))\n    print(kind[P](10), kind[DType.float64](1.8), kind(Int32(4)), kind(String(\"s\")))\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "1 1 2\n12 3 3 4\n"
    );
}

#[test]
fn template_local_comptime_lane_binding_runs_per_instance() {
    // A local `comptime` binding of a lane binder (`comptime lane = dt`) is
    // an alias of the binder's parameter expression: the body is checked
    // once, a type naming the alias and a thunk calling a method on it
    // included, and closed per instance.
    let source = "def rebound[dt: DType](a: Scalar[dt]) -> Scalar[dt]:\n    comptime lane = dt\n    return a + Scalar[lane](1)\n\ndef single[dt: DType](a: Scalar[dt]) -> Scalar[dt]:\n    comptime lane = dt\n    comptime if lane.is_floating_point():\n        return a / Scalar[lane](2)\n    return a + Scalar[lane](2)\n\ndef main():\n    print(rebound[DType.int32](6), rebound[DType.float32](3.0))\n    print(single[DType.int64](5), single[DType.float16](5))\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "7 4.0\n7 2.5\n"
    );
}

#[test]
fn template_lane_def_value_binder_outside_lane_runs() {
    // A lane-keyed `def` is an ordinary generic `def`: a value binder a
    // runtime parameter names outside a lane slot (`n` of `a: Box[n]`) is
    // inferred from the argument's type, an erased origin beside the lane is
    // too, and a `thin` callable binder is bound from the brackets.
    let source = "struct Box[n: Int](Copyable):\n    var v: Int\n\n    def __init__(out self, v: Int):\n        self.v = v\n\ndef h[dt: DType, n: Int](a: Box[n], b: Scalar[dt]) -> Int:\n    return n\n\ndef o2[dt: DType, mut: Bool, //, origin: Origin[mut=mut]](ref[origin] x: Scalar[dt]) -> Scalar[dt]:\n    return x + 1\n\ndef twice(x: Int) -> Int:\n    return 2 * x\n\ndef c[dt: DType, f: def(Int) thin -> Int](x: Scalar[dt]) -> Int:\n    return f(Int(x))\n\ndef main():\n    var a = Int32(4)\n    print(h(Box[3](0), Int32(1)), h[DType.int8, 2](Box[2](0), Int8(1)))\n    print(o2(a), c[DType.int8, twice](Int8(3)))\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "3 2\n5 6\n"
    );
}

#[test]
fn method_own_binders_run_per_call() {
    // A method with a bounded binder of its own is a generator the
    // elaborator instantiates per call, beside its struct's binder on a
    // generic struct's instance.
    let source = "struct Box[T: Copyable & Deinitable](Movable):\n    var count: Int\n\n    def __init__(out self, count: Int):\n        self.count = count\n\n    def echo[U: Copyable & Deinitable](self, other: U) -> U:\n        return other.copy()\n\nstruct Plain:\n    var x: Int\n\n    def __init__(out self, x: Int):\n        self.x = x\n\n    def echo[U: Copyable & Deinitable](self, other: U) -> U:\n        return other.copy()\n\ndef main():\n    var b = Box[Int](4)\n    print(b.echo[String](\"e\"), b.echo(7))\n    var p = Plain(7)\n    print(p.echo(1.5))\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "e 7\n1.5\n"
    );
}

#[test]
fn method_own_lane_runs_per_call() {
    // A method keyed on its own `DType` or width binder, a body constructing
    // at that lane included, is checked once; the elaborator closes the lane
    // per call.
    let source = "struct Box:\n    var x: Int\n\n    def __init__(out self, x: Int):\n        self.x = x\n\n    def lanes[w: Int](self) -> Int:\n        var v = SIMD[DType.int32, w](self.x)\n        return len(v) + Int(v.reduce_add())\n\n    def kind[dt: DType](self, y: Int) -> Int:\n        var one = Scalar[dt](y + self.x)\n        return Int(one * one)\n\n    def twice[dt: DType](self, a: Scalar[dt]) -> Scalar[dt]:\n        return a + a\n\ndef main():\n    var b = Box(3)\n    print(b.lanes[4](), b.lanes[2]())\n    print(b.kind[DType.int16](2), b.kind[DType.uint8](1), b.twice(Int16(5)))\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "16 8\n25 16 10\n"
    );
}

#[test]
fn template_value_struct_methods_are_served_on_the_generator() {
    // A struct whose value binder is a lane width (`Width[n: Int]` spelling
    // `SIMD[dt, Self.n]`) is a generator, and a method keyed on its own
    // binder is instantiated per call with the struct's binder and its own
    // bound.
    let source = "struct Width[n: Int]:\n    def __init__(out self):\n        pass\n\n    def rep[dt: DType](self, a: SIMD[dt, Self.n]) -> SIMD[dt, Self.n]:\n        return a + a\n\n    def sized[dt: DType](self, a: SIMD[dt, Self.n]) -> Int:\n        return Self.n + len(a)\n\n    def widen[w: Int](self) -> SIMD[DType.int32, w]:\n        return SIMD[DType.int32, w](Self.n)\n\ndef main():\n    var w = Width[4]()\n    print(w.rep[DType.int16](SIMD[DType.int16, 4](1, 2, 3, 4)))\n    print(w.sized(SIMD[DType.uint8, 4](1)), w.widen[2]())\n";
    let compiler = Compiler::default();
    let program = compiler.compile_unlinked(source).expect("compile");
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "[2, 4, 6, 8]\n8 [4, 4]\n"
    );
}

/// Compile `source` as a linked entry module, which gives it a module path
/// an unlinked source lacks.
fn compile_entry(compiler: &Compiler, source: &str) -> mojito::compiler::CompiledProgram {
    compiler
        .compile_source(source, std::path::Path::new("template_methods.mojo"))
        .expect("compile")
}

const METHOD_GETTERS: &str = "@fieldwise_init\nstruct Counter[T: Copyable & Movable & Deinitable](Copyable):\n    var item: Self.T\n    var count: Int\n    var active: Bool\n\n    def size(self) -> Int:\n        return self.count\n\n    def doubled(self, extra: Int) -> Int:\n        return self.count + self.count + extra\n\n    def is_active(self) -> Bool:\n        return self.active\n\ndef main():\n    var a = Counter(7, 3, True)\n    var b = Counter(String(\"x\"), 5, False)\n    print(a.size(), a.doubled(1), a.is_active())\n    print(b.size(), b.doubled(2), b.is_active())\n";

#[test]
fn generic_struct_method_instances_run() {
    // A generic struct's method is checked once, with the struct's
    // parameters symbolic, and its MIR is instantiated per instance.
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, METHOD_GETTERS);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "3 7 True\n5 12 False\n"
    );
}

/// Compile `source` as a linked entry module and assert it prints
/// `expected`.
fn assert_entry_output(source: &str, expected: &str) {
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        expected
    );
}

#[test]
fn template_method_statements_run() {
    // Receivers beyond a read `self`, a `where` clause, scalar locals and
    // field writes, `if`, `while`, a discarded call, and a sibling call that
    // passes a scalar.
    assert_entry_output(
        include_str!("../assets/ok/template_method_statements.mojo"),
        "4 51\n0 12\n10 20\n10 55\n9 20\n64 64\n9 39\n",
    );
}

#[test]
fn template_method_moves_run() {
    // A whole value of a parameter type moved between a `var` parameter, a
    // local, a field, and the result. `Keep`'s local is linear in the
    // template and deletable in each instance; `Pair`'s copies are owed per
    // instance.
    assert_entry_output(
        include_str!("../assets/ok/template_method_moves.mojo"),
        "1 3\n1 z\n1 9\n0 4 0 1 x\n4 q 2\n2 1 2\nr l r\n",
    );
}

#[test]
fn template_method_var_self_run() {
    // A `var self` method returning `self^`, which owes `Movable` at the
    // instance's type; the owned `List` iterator's `__iter__` is one.
    assert_entry_output(
        include_str!("../assets/ok/template_method_var_self.mojo"),
        "1 1 x 4\n4\n5\n",
    );
}

#[test]
fn template_method_variadic_initializer_run() {
    // An initializer collecting `var *values`, with a `None` default.
    assert_entry_output(
        include_str!("../assets/ok/template_method_variadic_initializer.mojo"),
        "3 2\n2 2\n",
    );
}

#[test]
fn template_method_reference_results_run() {
    // A `ref self` accessor returning a field or a pointer slot as a handle,
    // behind a scalar guard or the bundled bounds check that aborts.
    assert_entry_output(
        include_str!("../assets/ok/template_method_reference_result.mojo"),
        "1 0 1\na 0 a\n3 0 3\nz y\n4 4\n",
    );
}

#[test]
fn template_method_reference_calls_run() {
    // A reference-returning call on a field of `self`, forwarded as the
    // method's own reference result or read by value. `Rack`'s template marks
    // no copyable read; its `Int` instance does and its `Token` one does not.
    assert_entry_output(
        include_str!("../assets/ok/template_method_reference_call.mojo"),
        "4\n3 4\n8\n9\ny\nx y\n",
    );
}

#[test]
fn template_method_subscript_stores_run() {
    // A store through a subscript of `self` or of one of its fields: a scalar
    // field of a reference getter's element, a scalar or a whole value
    // through a declared setter, a scalar element stored whole or augmented
    // through the mutable reference its getter yields or through a value
    // getter and a setter, and a struct element's in-place dunder.
    assert_entry_output(
        include_str!("../assets/ok/template_method_subscript_store.mojo"),
        "8 0 31\n6 3 7 11\n0 51\ny 1 z 5\n2 3 4 8\n1 3 8 w\n",
    );
}

#[test]
fn template_method_parameter_built_stores_run() {
    // An augmented element store whose value getter reads a subscripted
    // value built over the parameter, or whose element is the parameter
    // itself and updates through its bound's `__iadd__`: the getter is
    // realized on the instance's receiver and the dunder re-selected on the
    // instance's element type. A module `def` updating a `mut` parameter
    // through its bound's `__iadd__` is re-selected the same way.
    assert_entry_output(
        include_str!("../assets/ok/template_method_parameter_built_store.mojo"),
        "2 2 6 9\n1 4 32 41\n3 21\n",
    );
}

#[test]
fn template_method_inplace_places_run() {
    // An augmented assignment to a field, a `mut` parameter, or a `var`
    // local through its in-place dunder: one dispatched through the bare
    // parameter's bound, raising or not, is re-selected on the instance's
    // type, and a struct's own dunder, raising or not, is realized on that
    // struct, its clone where it has one.
    assert_entry_output(
        include_str!("../assets/ok/template_method_inplace_place.mojo"),
        "6 5 6 2 17\n8 5 8 6\nnegative 8\n5 21 1 9 4 31\n5 1 41 21\n5 5 7\nnegative 5\n9 8 13\n",
    );
}

#[test]
fn template_method_borrowed_parameters_run() {
    // A `mut` or bare `ref` parameter is bound from its convention alone: a
    // `mut` one may be stored to, scalar or whole, and a `ref` one is read.
    assert_entry_output(
        include_str!("../assets/ok/template_method_borrowed_parameter.mojo"),
        "5\n1 mine\n7 held\nTrue True\n0\n",
    );
}

#[test]
fn template_method_reference_locals_run() {
    // A `ref` declaration over `self`, a field, a parameter, a local, or a
    // reference call, then read, copied out, stored through, or forwarded as
    // the method's own reference result.
    assert_entry_output(
        include_str!("../assets/ok/template_method_reference_local.mojo"),
        "3 0 3\n5 x\n4 y\n2 2 2 2\n4 4\n9 q\n5 x\n",
    );
}

#[test]
fn template_method_reference_receivers_run() {
    // A field read or a closed method call through a reference call's result
    // or a `ref` local, over a closed referent and a generic one.
    assert_entry_output(
        include_str!("../assets/ok/template_method_reference_receiver.mojo"),
        "1 0 3 2\n4 y\n10 0 4 3\n",
    );
}

#[test]
fn template_method_reference_arguments_run() {
    // A `ref` local, a field reached through a reference, and a reference
    // call's result handed to a read, a `var`, and a `mut` parameter, and a
    // `ref` local lent to a hand-written constructor's `ref` parameter.
    assert_entry_output(
        include_str!("../assets/ok/template_method_reference_argument.mojo"),
        "2 1 2 1\n2 1 2 1\n2 1 2 1\n2 2 2 1\n1 1 2 2\n",
    );
}

#[test]
fn template_method_sibling_views_run() {
    // A sibling call whose result is a view over `self`: returned as is,
    // wrapped by a fieldwise or a hand-written constructor, spelled through a
    // `comptime` alias as `Dict.keys` is, and bound to a local. The call's
    // loan and the origin its result binds name the receiver.
    assert_entry_output(
        include_str!("../assets/ok/template_method_sibling_view.mojo"),
        "2 1 2 1\n2 1 12 11\n2 1\n",
    );
}

#[test]
fn template_method_receiver_pointers_run() {
    // A pointer to `self` or a field of it rebound to the whole receiver, handed
    // to a fieldwise or a hand-written constructor from a read or a `mut`
    // receiver, as `Set.__iter__` and `Dict.__iter__` build their borrowed
    // iterators. Both provenances root at the instance's own `self`.
    assert_entry_output(
        include_str!("../assets/ok/template_method_receiver_pointer.mojo"),
        "1 0\n12 11\n2 1\n2 1\na 7\nk 2\n",
    );
}

#[test]
fn template_method_immutable_sibling_views_run() {
    // A sibling's `ImmOrigin` view wrapped by a construction, returned and
    // bound to a local: the construction's immutable-binder record names the
    // view's slot under the wrapping field, which no instance changes.
    assert_entry_output(
        include_str!("../assets/ok/template_method_immutable_sibling_view.mojo"),
        "2 1\n2 1\n",
    );
}

#[test]
fn template_method_temporary_receivers_run() {
    // A method called on a call's temporary result: a sibling's view over
    // `self`, a sibling's owned copy of `Self`, a field's copied list, and a
    // field's stripped string view, alone, with an argument, as operands, and
    // bound to a local.
    assert_entry_output(
        include_str!("../assets/ok/template_method_temporary_receiver.mojo"),
        "2 1 1 0\n3 1 2 1\n4 2 2 1\n2 1 AB C\n",
    );
}

#[test]
fn template_method_parameter_receivers_run() {
    // A method called on a parameter: on a read one alone, as an operator's
    // operand, bound to a local, and on its field; on a `mut` and a `var`
    // one, mutating it.
    assert_entry_output(
        include_str!("../assets/ok/template_method_parameter_receiver.mojo"),
        "True False\n4 z\n2 2\n1 1\nTrue False\n2 2 2 2\n4 4\n",
    );
}

#[test]
fn template_method_subscripted_receivers_run() {
    // A method called on a subscripted element: a bare parameter's
    // requirement on `self.items[j]`, and a copy of an element's field
    // through a read parameter (`other.entries[i].key.copy()`) beside the
    // built-in `len` of that field, as `Dict.update` spells it.
    assert_entry_output(
        include_str!("../assets/ok/template_method_subscripted_receiver.mojo"),
        "2 3 3 2\n22 2 11 1\n8 8 10 10\n6 3 k 3\n2 3 2 2 y\n",
    );
    // A scalar element of a `mut` parameter's field, stored augmented
    // through its getter's mutable reference and stored whole.
    assert_entry_output(
        "struct Tick[T: Copyable & Movable & Deinitable](Copyable, Movable):\n    var counts: List[Int]\n    var items: List[Self.T]\n\n    def __init__(out self, var items: List[Self.T]):\n        self.counts = [0, 5]\n        self.items = items^\n\n    def tick(self, mut other: Tick[Self.T], i: Int):\n        other.counts[i] += 1\n        other.counts[0] = self.counts[i]\n\ndef main():\n    var l1: List[Int] = [1]\n    var l2: List[Int] = [2]\n    var a = Tick[Int](l1^)\n    var b = Tick[Int](l2^)\n    a.tick(b, 1)\n    var l3: List[String] = [\"x\"]\n    var l4: List[String] = [\"y\"]\n    var s = Tick[String](l3^)\n    var t = Tick[String](l4^)\n    s.tick(t, 0)\n    print(b.counts[0], b.counts[1], t.counts[0], t.counts[1])\n",
        "5 6 0 5\n",
    );
}

#[test]
fn template_method_element_field_results_run() {
    // A reference result reached through a subscripted element's field,
    // read and written through, and `Dict.__getitem__`, which returns one.
    assert_entry_output(
        include_str!("../assets/ok/template_method_element_field_result.mojo"),
        "15\n20\n2\na\nbcd\n3\n7\n",
    );
}

#[test]
fn template_method_raises_run() {
    // A method that raises: `Error("…")` under a bare `raises`, and a
    // construction of the declared error type, built over the struct's
    // parameter or closed, under a typed one, one of them from a method
    // returning a reference.
    assert_entry_output(
        include_str!("../assets/ok/template_method_raises.mojo"),
        "7\nseven\n7 seven\nerror: empty slot\nerror: SlotError\n1 2 1\nerror: Exhausted\n",
    );
}

#[test]
fn template_method_binder_construction_runs() {
    // A construction of the method's own `[H: Hasher & Defaultable &
    // Deinitable]` binder, closed per call, and the fresh hasher read through
    // `finish`.
    assert_entry_output(
        include_str!("../assets/ok/template_method_binder_construction.mojo"),
        "True False\nTrue False\nTrue False\n",
    );
}

#[test]
fn template_method_hash_leaf_runs() {
    // A multi-lane vector handed to a hasher, which no other body hashed:
    // the leaf is closed, so every instance records the template's again.
    assert_entry_output(
        include_str!("../assets/ok/template_method_hash_leaf.mojo"),
        "True False\nFalse\nTrue False\nTrue False\n",
    );
}

#[test]
fn template_method_generic_calls_run() {
    // A generic module function called on a value of the struct's parameter
    // type, a field or a loop element, as the bundled `Set.__hash__` does:
    // the template binds the selection and each instance re-keys the
    // application.
    assert_entry_output(
        include_str!("../assets/ok/template_method_generic_call.mojo"),
        "True True True\nTrue True\nTrue True\nTrue True\n",
    );
}

#[test]
fn template_method_vector_hash_leaf_runs() {
    // A bound `__hash__` on a sized scalar or a multi-lane vector instance:
    // the elaborator instantiates the hasher's leaf at each instance's lane,
    // and the instance's `digest` over the hasher with it.
    assert_entry_output(
        include_str!("../assets/ok/template_method_vector_hash_leaf.mojo"),
        "5089976597503910097\nTrue True\n",
    );
    assert_entry_output(
        include_str!("../assets/ok/template_method_vector_instance.mojo"),
        "1547189026303444902\n",
    );
}

#[test]
fn template_method_simd_leaf_runs() {
    // A `Hasher`'s `_update_with_simd(mut self, value: SIMD[_, _])` is a
    // generator over its inferred dtype and width, instantiated per leaf.
    assert_entry_output(
        include_str!("../assets/ok/template_method_simd_leaf.mojo"),
        "12638128926439346813 8559387686524852476\n5808589858502755950 2298681937012504952\n\
         12638149817160282822 11008053066886195656\n8026467504136239071 8296160167128612196\n\
         True False\n13725386680924731485 17471\n620445648566982762 12768243554632580026\n\
         10 20 2\n",
    );
}

#[test]
fn template_method_simd_leaf_default_bits_runs() {
    // `value.to_bits()` with its defaulted target over the wildcard vector
    // parameter: the template's target is the unsigned dtype of the lane's
    // width as a parameter expression, which each instance folds.
    assert_entry_output(
        include_str!("../assets/ok/template_method_simd_leaf_default_bits.mojo"),
        "12638128926439346813 12638149817160282822\n8026467504136239071 12638152016183539244\n\
         559230338672390537\n620445648566982762\n",
    );
}

#[test]
fn template_method_simd_leaf_default_bits_lanes_run() {
    // Lanes of a local holding `value.to_bits()` with its defaulted target,
    // each cast before use: a lane is a symbolic-lane scalar in the
    // template, which each instance folds with the cast's source.
    assert_entry_output(
        include_str!("../assets/ok/template_method_simd_leaf_default_bits_lanes.mojo"),
        "12638128926439346813 12638149817160282822\n8026467504136239071 12638152016183539244\n\
         559230338672390537\n620445648566982762\n",
    );
}

#[test]
fn value_keyed_struct_members_run() {
    // A struct keyed on a vector value and one keyed on a `DType` are
    // generators: the check sees each member once with the value symbolic,
    // and the elaborator instantiates it per key.
    assert_entry_output(
        include_str!("../assets/ok/template_value_keyed_struct.mojo"),
        "3 18 6\n2 20 10\n3751\n",
    );
}

#[test]
fn vector_alias_constructor_in_a_value_keyed_struct_runs() {
    // `Pair64(3, 5)` (a vector alias called as a constructor) types under the
    // symbolic check, and `Int(self.value)` over a `DType`-keyed struct's
    // symbolic lane is checked once and closed per instance.
    let source = "comptime Pair64 = SIMD[DType.uint64, 2]\n\n\n\
        struct Lane[dt: DType](Copyable, Movable):\n\
        \x20   var value: Scalar[Self.dt]\n\n\
        \x20   def __init__(out self, value: Int):\n\
        \x20       self.value = Scalar[Self.dt](value)\n\n\
        \x20   def widened(self) -> Int:\n\
        \x20       return Int(self.value) * 2\n\n\n\
        struct Seeded[key: Pair64](Copyable, Movable):\n\
        \x20   var first: UInt64\n\n\
        \x20   def __init__(out self):\n\
        \x20       var mixed = Self.key ^ Pair64(3, 5)\n\
        \x20       self.first = mixed[0]\n\n\n\
        def main():\n\
        \x20   print(Lane[DType.int16](21).widened())\n\
        \x20   print(Seeded[Pair64(1, 2)]().first)\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "42\n2\n"
    );
}

#[test]
fn template_method_struct_binder_construction_runs() {
    // A struct binder's construction (`Self.H()`) builds another type under
    // each instance: the elaborator constructs the substituted type.
    let source = "from std.hash import Hasher\nfrom std.hash.hasher import DefaultHasher\n\n\nstruct Mixer[H: Hasher](Movable):\n    var seed: Int\n\n    def __init__(out self, seed: Int):\n        self.seed = seed\n\n    def mix(self) -> UInt64:\n        var inner = Self.H()\n        inner.update(self.seed)\n        return inner^.finish()\n\n\ndef main():\n    var a = Mixer[DefaultHasher](3)\n    var b = Mixer[DefaultHasher](3)\n    print(a.mix() == b.mix())\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "True\n"
    );
}

#[test]
fn value_parameter_struct_methods_run() {
    // A struct with a scalar value parameter (`Grid[T, rows: Int]`, as
    // `Array`) or an origin parameter (`Span`) is a generator whose methods
    // are checked once with the parameter symbolic. A receiver origin naming
    // the method's own binder (`ref [o] self`) is instantiated per call too.
    assert_entry_output(
        include_str!("../assets/ok/template_method_value_parameter.mojo"),
        "2 3\na 2\n5 5 3\nz 2\n4 8 False 2 6 True\n2 2\n",
    );
}

#[test]
fn array_members_run() {
    // `Array`'s initializers, the copy and move ones among them, its
    // comparisons over pointer slots and over whole values, `__contains__`,
    // `unsafe_ptr`, `write_repr_to`, `deinit_with`, both `__iter__`
    // overloads, and the borrowed iterator's `__next__`.
    assert_entry_output(
        "def main():\n    var a: Array[Int, 3] = [1, 5, 2]\n    var b = Array[Int, 3](fill=4)\n    var c = Array[Int, 3]()\n    print(a == b, a != b, a < b, a <= b, a > b, a >= b)\n    print(5 in a, 7 in c, a.unsafe_ptr()[])\n    var d = a.copy()\n    var e = d^\n    def show(var element: Int):\n        print(element)\n\n    e^.deinit_with(show)\n    for x in b:\n        print(x)\n    for x in a^:\n        print(x)\n",
        "False True True True False False\nTrue False 1\n1\n5\n2\n4\n4\n4\n1\n5\n2\n",
    );
}

#[test]
fn template_raise_forms_run() {
    // A raised string literal, and a call of a raising sibling method or
    // module function, in a method and in a module-level `def` that raises.
    assert_entry_output(
        include_str!("../assets/ok/template_raise_forms.mojo"),
        "7 seven\nerror: empty slot\nerror: not ready\nerror: SlotError\n2 2\nerror: refused\n",
    );
}

#[test]
fn template_def_try_unpack_runs() {
    // A module-level `def` unpacking a direct call's result, declared and
    // assigned again, and guarding raising calls with a bare or a binding
    // `except`; the bundled `os.removedirs` is this shape.
    let compiler = Compiler::default();
    let program = compile_entry(
        &compiler,
        include_str!("../assets/ok/template_def_try_unpack.mojo"),
    );
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "4 4\n3 -1\nnegative\n5 6\n"
    );
    compile_entry(
        &compiler,
        "from std.os import removedirs\n\n\ndef main() raises:\n    removedirs(String(\"/nonexistent/mojito/a\"))\n",
    );
}

#[test]
fn template_method_raised_built_message_runs() {
    // `Error` of a `String` built by a closed operator over a construction
    // and a converted literal: nothing at the operator names a parameter.
    let source = "struct Slot[T: Copyable & Deinitable](Movable):\n    var item: Self.T\n    var full: Bool\n\n    def __init__(out self, var item: Self.T):\n        self.item = item^\n        self.full = False\n\n    def take(self) raises -> Self.T:\n        if not self.full:\n            raise Error(String(\"em\") + \"pty\")\n        return self.item.copy()\n\n\ndef main():\n    try:\n        print(Slot[Int](1).take())\n    except e:\n        print(e)\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "empty\n"
    );
}

#[test]
fn template_def_slice_stringify_runs() {
    // A keyword slice of a closed local, the stringify builtin, a whole
    // rebinding, a returned tuple display, `external_call`, a direct call's
    // result, and a raised `Error` of a built `String`; the bundled
    // `os.rmdir` and `path.split` are this shape.
    let compiler = Compiler::default();
    let program = compile_entry(
        &compiler,
        include_str!("../assets/ok/template_def_slice_stringify.mojo"),
    );
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "ban ana\n xyz\n/a/b c\nclose failed: -1 Err: Bad file descriptor\n\
         close failed: -1 Err: Bad file descriptor\n\
         Can not remove directory: /nonexistent/mojito/a Err: No such file or directory\n"
    );
}

#[test]
fn template_def_bound_conversion_runs() {
    // `Int`, `Float64`, and `Bool` of a parameter whose binder carries the
    // conversion's bound, at a scalar and at a struct read in place through
    // its dunder, and of a generic struct's field or local; the bundled
    // `stat.S_ISDIR` family is this shape.
    let compiler = Compiler::default();
    let program = compile_entry(
        &compiler,
        include_str!("../assets/ok/template_def_bound_conversion.mojo"),
    );
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "16384 32768\n3.5 2.5\nTrue False\nTrue False\n7 3.0\nTrue False False\n"
    );
}

#[test]
fn template_def_type_alias_runs() {
    // `c_int = Int32` spelled in an `external_call` result type, a
    // construction, and a local's annotation expands once in the one check
    // of the body.
    let compiler = Compiler::default();
    let program = compile_entry(
        &compiler,
        include_str!("../assets/ok/template_def_type_alias.mojo"),
    );
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "-1\n-1\n"
    );
}

#[test]
fn template_def_defaulted_parameter_runs() {
    // Literal defaults (`label: String = "tag"`, `offset: Int = -1`,
    // `note: Optional[Int] = None`) are the callee's to evaluate, left out
    // or supplied.
    let compiler = Compiler::default();
    let program = compile_entry(
        &compiler,
        include_str!("../assets/ok/template_def_defaulted_parameter.mojo"),
    );
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "1 tag 0.5 7 False\ntag\ns x 1.5 3 True\nx\n2\n3\n5\n"
    );
}

#[test]
fn template_def_constructed_default_runs() {
    // A default constructing a declared struct from literals
    // (`sep: String = String("-")`) is the callee's to evaluate, as a
    // literal default is, left out or supplied.
    let source = "@fieldwise_init\nstruct Pair(ImplicitlyCopyable, Movable):\n    var a: Int\n    var b: Int\n\n\ndef join[T: Copyable & Deinitable](x: T, sep: String = String(\"-\")) -> String:\n    return sep\n\n\ndef span[T: Copyable & Deinitable](x: T, p: Pair = Pair(1, b=2)) -> Int:\n    return p.a + p.b\n\n\ndef main():\n    print(join(1), join(\"a\"), join(2, \"+\"))\n    print(span(1), span(\"a\"), span(2, Pair(10, 20)))\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "- - +\n3 3 30\n"
    );
}

#[test]
fn template_method_explicit_destroy_call_runs() {
    // A consuming call on a `^` transfer: a named `deinit self` destructor on
    // a local or on a field of a consumed `self`, a `var self` method, and a
    // `deinit self` requirement through a bound, whose instance's struct is
    // asked again whether it names a destructor.
    assert_entry_output(
        include_str!("../assets/ok/template_method_explicit_destroy_call.mojo"),
        "2 3 5\n6 7\n8 9\n10 22 1\n",
    );
}

#[test]
fn template_method_copied_consuming_receiver_runs() {
    // A consuming call on a named place the call copies first: `or_else` on
    // a field of a read parameter, of `self`, on a local, and on a parameter
    // built over the struct's parameter, and a `var self` requirement through
    // a bound. A direct call of a scalar module function runs beside them.
    assert_entry_output(
        include_str!("../assets/ok/template_method_copied_consuming_receiver.mojo"),
        "3 2\n3 6\n7 9\nx z\n4 60\n",
    );
}

#[test]
fn template_method_copied_receivers_run() {
    // A read method copying `self` into a `var` local, then storing a scalar,
    // a whole value, or an in-place update to the local's fields and reading
    // them back. `Span`'s contiguous slice stores a pointer offset the same way.
    assert_entry_output(
        include_str!("../assets/ok/template_method_copied_receiver.mojo"),
        "1 2 1 1\n5 q\n2 1\n2 2 3 2 b\n",
    );
}

#[test]
fn template_method_tuple_elements_run() {
    // Elements of a tuple-typed local read at literal indices, from a closed
    // tuple, one built over the struct's parameter, and `slice.indices(n)`,
    // as `List`'s strided slice reads its bounds; an element of the
    // parameter's type is also bound to a `var`, annotated or not, and
    // returned whole.
    assert_entry_output(
        include_str!("../assets/ok/template_method_tuple_element.mojo"),
        "3 5\n40 60\n7 w 7 w\n7 w\n1 2\n3 1 5 4 d a\n",
    );
}

#[test]
fn template_method_discarded_values_run() {
    // A whole value of the struct's parameter type discarded with `_ =`: a
    // local bound from a tuple element or a field, a field of `self`, a
    // parameter, and a local transferred out with `^`.
    assert_entry_output(
        include_str!("../assets/ok/template_method_discarded_value.mojo"),
        "3 5\n4 6\n5 7\n6 8\n",
    );
}

#[test]
fn module_constants_do_not_reach_bundled_compile_time_binders() {
    // `Tuple`'s teardowns index their pack with a `comptime for` variable
    // `i` and type their callable binder `def[index: Int](Ts[index])`: a
    // user's module constant of either spelling is not in scope there.
    for name in ["i", "index"] {
        let source = format!(
            "comptime {name} = 40\n\ndef main():\n    var t = (1, String(\"a\"))\n    print({name}, t[1])\n"
        );
        let compiler = Compiler::default();
        let program = compile_entry(&compiler, &source);
        assert_eq!(
            compiler.execute(&program).expect("execute").output,
            "40 a\n",
            "{name}"
        );
    }
}

#[test]
fn tuple_members_run() {
    // Every member of `Tuple` runs from its template: the static `__len__`
    // over its pack length, the initializer relocating its pack whole, the
    // element accessor, the synthesized `copy`, `__contains__`,
    // `write_repr_to`, and the consuming teardowns.
    let source = "def main():\n    var t = (1, String(\"a\"))\n    print(len(t), Tuple[Int, String].__len__())\n    print(t[0], t[1])\n    var c = t.copy()\n    print(c[1], 1 in t, String(\"b\") in t)\n    print(repr(t))\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&program).expect("execute").output,
        "2 2\n1 a\na True False\nTuple[SIMD[DType.int, 1], String](Int(1), 'a')\n"
    );
}

#[test]
fn template_method_defaulted_destructor_runs() {
    // A named destructor called with its argument left to its default
    // (`ticket^.finish()`), which is evaluated in the callee's scope, runs
    // per instance.
    let source = "@explicit_destroy(\"finish the ticket\")\nstruct Ticket(Movable, Deinitable where False):\n    var id: Int\n\n    def __init__(out self, id: Int):\n        self.id = id\n\n    def finish(deinit self, bonus: Int = 1) -> Int:\n        return self.id + bonus\n\n\nstruct Desk[T: Copyable & Deinitable](Movable):\n    var count: Int\n\n    def __init__(out self):\n        self.count = 0\n\n    def spend(self, n: Int) -> Int:\n        var ticket = Ticket(n)\n        return ticket^.finish()\n\n\ndef main():\n    print(Desk[Int]().spend(1))\n";
    assert_entry_output(source, "2\n");
}

#[test]
fn template_method_struct_argument_runs() {
    // An instance argument that is a struct declaring fields of its own
    // parameter types is judged with those fields at its own arguments, so
    // `Pair[Int, String]` is plain data as `Int` is.
    assert_entry_output(
        "@fieldwise_init\nstruct Pair[K: Copyable & Deinitable, V: Copyable & Deinitable](Copyable):\n    var key: Self.K\n    var value: Self.V\n\n\nstruct Shelf[T: Copyable & Deinitable](Movable):\n    var item: Self.T\n    var uses: Int\n\n    def __init__(out self, var item: Self.T):\n        self.item = item^\n        self.uses = 0\n\n    def bump(mut self) -> Int:\n        self.uses += 1\n        return self.uses\n\n    def replace(mut self, var item: Self.T) -> Int:\n        self.item = item^\n        return self.bump()\n\n\ndef main():\n    var a = Shelf[Pair[Int, String]](Pair[Int, String](1, \"one\"))\n    var b = Shelf[Int](7)\n    print(a.bump(), b.bump())\n    print(a.replace(Pair[Int, String](2, \"two\")), b.replace(8))\n    print(a.item.key, a.item.value, b.item)\n",
        "1 1\n2 2\n2 two 8\n",
    );
}

#[test]
fn template_method_built_over_locals_run() {
    // A local whose type is built over the struct's parameter: a bundled
    // collection moved out, handed on, or left unused, a hand-written struct
    // named or inferred at its construction, and a view a constructor's `ref`
    // parameter infers. Each binding's deletability is judged again at the
    // instance's type. Such a local is also a receiver and `len`'s operand.
    assert_entry_output(
        include_str!("../assets/ok/template_method_built_over_local.mojo"),
        "0 0 3 3\n2 y 5 z\n4 4 1 1\n0 0 4 x 0 0\n",
    );
}

#[test]
fn template_method_explicit_applications_run() {
    // A generic module function applied to the struct's parameter
    // (`unsafe_alloc[Self.T](n)`), stored to a field or bound to a local
    // that later lands in one, and an untracked pointer field handed to a
    // constructor's read parameter.
    assert_entry_output(
        include_str!("../assets/ok/template_method_explicit_application.mojo"),
        "8\n8\n3\n",
    );
}

#[test]
fn template_method_constructions_run() {
    // A `copy:` construction of the struct's own type, a fieldwise
    // construction, a bundled collection over the struct's parameter, and a
    // hand-written constructor family retargeted to the instance's own
    // `__init__` clone, as a result, a field store, and a local.
    assert_entry_output(
        include_str!("../assets/ok/template_method_construction.mojo"),
        "1 2 x 3 0 0\n1 x 1 2 x\n1 0 x 7\n1 1 5 y\n0 0\n",
    );
}

#[test]
fn template_method_converting_call_arguments_run() {
    // A literal and a whole value of the struct's parameter type, each
    // converted at a sibling call's argument. The conversion is recorded
    // twice — at the argument and in the call's boundary — and the
    // elaborator substitutes the instance's `Wrapper` at both.
    assert_entry_output(
        include_str!("../assets/ok/template_method_converting_call_argument.mojo"),
        "4 2 7\n4 2 7\n",
    );
}

#[test]
fn template_method_converting_closed_bindings_run() {
    // A literal converted into a closed struct at an annotated binding: the
    // local holds the struct, not the scalar it was converted from.
    assert_entry_output(
        include_str!("../assets/ok/template_method_converting_argument.mojo"),
        "count 4 flag True 5\ncount 4 flag True hi\n",
    );
}

#[test]
fn template_method_converting_bindings_run() {
    // An annotated `var` whose value converts to a declared type built over
    // the struct's parameter: a literal and a whole value of the parameter
    // type, each reaching the instance's own constructor clone; an
    // annotation equal to the value's type, which converts nothing; and a
    // scalar annotation, whose local stays a scalar.
    assert_entry_output(
        include_str!("../assets/ok/template_method_converting_binding.mojo"),
        "4 6 5 0\n4 6 hi 0\n3 m 4.0 4.0\n",
    );
}

#[test]
fn template_method_operator_dispatch_runs() {
    // Equality, `!=`, and an ordering over two places of the struct's
    // parameter type; `!=` served by `Equatable`'s default `__ne__`, which
    // calls the instance's `__eq__` (`Tag` declares no `__ne__`); and `+`
    // over two places whose type is built over the parameter, whose result
    // is a temporary of that type rather than a `Bool`.
    assert_entry_output(
        include_str!("../assets/ok/template_method_operator_dispatch.mojo"),
        "False True False True\n1 2\nTrue True True False\nFalse False 1\n3 7\n",
    );
}

#[test]
fn template_method_operator_operands_runs() {
    // A sibling call's result, a nested operator, and a right-hand literal
    // as operands: a temporary records nothing in either check, a place
    // under a consuming dunder is copied in the template already, and a
    // literal reaches `Meter[Self.T]` through the template's own conversion.
    assert_entry_output(
        include_str!("../assets/ok/template_method_operator_operands.mojo"),
        "True False True False\n1 5 6 8\nTrue False True False\n3 9 4 12\nFalse False True True\n",
    );
}

#[test]
fn template_method_reflected_operator_runs() {
    // A literal or closed scalar left operand dispatches the right operand's
    // reflected dunder: the template's `Reflected` op
    // stands, and each instance names the dunder again, an overloaded one
    // by its key.
    assert_entry_output(
        include_str!("../assets/ok/template_method_reflected_operator.mojo"),
        "2 4 2.5 7.5\n9 7 -0.5 -2.5\n3 7\n3 5 3 1\n",
    );
}

#[test]
fn template_method_bounded_arithmetic_runs() {
    // `a + b` and `a / b` under bounds declaring them: the template's
    // result is the operand's own type, so the operator is a temporary
    // where the body puts it, and each instance calls its own dunder.
    let source = r"trait Arith(Copyable, Deinitable, Movable):
    def __add__(self, other: Self) -> Self: ...
    def __truediv__(self, other: Self) -> Self: ...


@fieldwise_init
struct Q(Arith, ImplicitlyCopyable, Writable):
    var n: Int

    def __add__(self, other: Self) -> Self:
        return Q(self.n + other.n)

    def __truediv__(self, other: Self) -> Self:
        return Q(self.n // other.n)


@fieldwise_init
struct R(Arith, ImplicitlyCopyable, Writable):
    var x: Float64

    def __add__(self, other: Self) -> Self:
        return R(self.x + other.x)

    def __truediv__(self, other: Self) -> Self:
        return R(self.x / other.x)


struct Acc[T: Arith](Movable):
    var first: Self.T
    var second: Self.T

    def __init__(out self, var first: Self.T, var second: Self.T):
        self.first = first^
        self.second = second^

    def total(self) -> Self.T:
        return self.first + self.second

    def bound(self) -> Self.T:
        var sum = self.first + self.second
        return sum^

    def ratio(self) -> Self.T:
        return self.first / self.second

def main():
    var a = Acc[Q](Q(1), Q(2))
    var b = Acc[R](R(1.5), R(0.5))
    print(a.total().n, b.total().x)
    print(a.bound().n, b.bound().x)
    print(a.ratio().n, b.ratio().x)
";
    assert_entry_output(source, "3 2.0\n3 2.0\n0 3.0\n");
}

#[test]
fn template_method_consuming_operand_runs() {
    // A dunder that takes its operand by value copies the place the operator
    // reads, which the symbolic template never recorded. The instance owes
    // the copy and that its own type is implicitly copyable. (A mismatched
    // `__eq__` beside the library `Equatable` is R1616.)
    let source = r"trait SameByValue:
    def __eq__(self, var other: Self) -> Bool: ...


@fieldwise_init
struct Coin(Copyable, Deinitable, ImplicitlyCopyable, Movable, SameByValue):
    var value: Int

    def __eq__(self, var other: Coin) -> Bool:
        return self.value == other.value

struct Pair[T: ImplicitlyCopyable & SameByValue & Deinitable](Movable):
    var first: Self.T
    var second: Self.T

    def __init__(out self, var first: Self.T, var second: Self.T):
        self.first = first^
        self.second = second^

    def same(self) -> Bool:
        return self.first == self.second

def main():
    var b = Pair[Coin](Coin(3), Coin(3))
    var c = Pair[Coin](Coin(3), Coin(4))
    print(b.same(), c.same())
";
    assert_entry_output(source, "True False\n");
}

#[test]
fn template_method_consuming_conversion_runs() {
    // The conversion's constructor is selected once, with `T` symbolic, and
    // the instance runs that selection at its own types.
    let source = "struct Wrapper[T: Copyable & Deinitable](Copyable, Deinitable, Movable):\n    var value: Self.T\n\n    @implicit\n    def __init__(out self, var value: Self.T):\n        self.value = value^\n\nstruct Holder[T: Copyable & Deinitable](Deinitable, Movable):\n    var item: Self.T\n\n    def __init__(out self, var item: Self.T):\n        self.item = item^\n\n    def keep(self, box: Wrapper[Self.T]) -> Int:\n        return 7\n\n    def boxed(self) -> Int:\n        return self.keep(self.item)\n\ndef main():\n    var number = Holder[Int](5)\n    print(number.boxed())\n";
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, source);
    assert_eq!(compiler.execute(&program).expect("execute").output, "7\n");
}

#[test]
fn template_method_view_bindings_run() {
    // An annotation left to inference takes the value's own type, and the
    // view conversion, at a binding or at a sibling's argument, borrows its
    // source place as the template's did: each instance re-selects the
    // conversion and keeps the borrow, read or mutable.
    assert_entry_output(
        include_str!("../assets/ok/template_method_view_binding.mojo"),
        "2 2\n2 2\n3 3\n3 3\n",
    );
}

#[test]
fn template_method_bound_witness_shapes_run() {
    // Each instance re-selects the witness a call through the bound names:
    // an overload member the arity picks, a `[H: Hasher]` binder a concrete
    // hasher closes, a `mut self` requirement, and a
    // `var self` one the receiver's `^` transfer consumes.
    assert_entry_output(
        include_str!("../assets/ok/template_method_bound_witness_shapes.mojo"),
        "T3 B3 3 s\nT3 B3 3 s\nTrue True\nTrue True\nFalse\n15\n",
    );
}

#[test]
fn template_method_same_arity_witness_overloads_run() {
    // Two `total` members take one argument each, and the instance selects
    // the one witnessing the requirement, never ranking the set: a
    // `String` or `Float64` rival does not compete.
    assert_entry_output(
        "trait Tally:\n    def total(self, by: Int) -> Int:\n        ...\n\n\nstruct Counter(Copyable, Deinitable, Movable, Tally):\n    var count: Int\n\n    def __init__(out self, count: Int):\n        self.count = count\n\n    def total(self, by: Int) -> Int:\n        return self.count + by\n\n    def total(self, by: String) -> Int:\n        return self.count\n\n\nstruct Ledger[T: Copyable & Deinitable & Tally](Movable):\n    var entry: Self.T\n\n    def __init__(out self, var entry: Self.T):\n        self.entry = entry^\n\n    def sum(self) -> Int:\n        return self.entry.total(1)\n\n\ndef main():\n    print(Ledger[Counter](Counter(2)).sum())\n",
        "3\n",
    );
    assert_entry_output(
        "trait Tally:\n    def total(self, by: Int) -> Int:\n        ...\n\n\nstruct Counter(Copyable, Deinitable, Movable, Tally):\n    var count: Int\n\n    def __init__(out self, count: Int):\n        self.count = count\n\n    def total(self, by: Float64) -> Int:\n        return self.count + 10\n\n    def total(self, by: Int) -> Int:\n        return self.count + by\n\n\nstruct Ledger[T: Copyable & Deinitable & Tally](Movable):\n    var entry: Self.T\n    var step: Int\n\n    def __init__(out self, var entry: Self.T):\n        self.entry = entry^\n        self.step = 4\n\n    def sum(self) -> Int:\n        return self.entry.total(1)\n\n    def stepped(self) -> Int:\n        return self.entry.total(self.step)\n\n\ndef main():\n    var ledger = Ledger[Counter](Counter(2))\n    print(ledger.sum(), ledger.stepped())\n",
        "3 6\n",
    );
}

#[test]
fn template_method_ranked_witness_overloads_run() {
    // Each instance selects the `total` member witnessing the requirement,
    // whatever the argument (an operator, a call, a field): a defaulted
    // `Float64` rival, a generic one, and a `var` one do not compete.
    assert_entry_output(
        "trait Tally:\n    def total(self, by: Int) -> Int:\n        ...\n\n\nstruct Counter(Copyable, Deinitable, Movable, Tally):\n    var count: Int\n    var name: String\n\n    def __init__(out self, count: Int):\n        self.count = count\n        self.name = String(\"n\")\n\n    def total(self, by: Int) -> Int:\n        return self.count + by\n\n    def total(self, by: String) -> Int:\n        return self.count\n\n    def total[U: Writable](self, by: U) -> Int:\n        return -1\n\n    def total(self, by: Float64, scale: Int = 3) -> Int:\n        return -2\n\n    def total[U: Copyable & Deinitable & Intable](self, var by: U) -> Int:\n        return -4\n\n\nstruct Ledger[T: Copyable & Deinitable & Tally](Movable):\n    var entry: Self.T\n    var step: Int\n\n    def __init__(out self, var entry: Self.T):\n        self.entry = entry^\n        self.step = 2\n\n    def sum(self) -> Int:\n        return self.entry.total(self.step + 1)\n\n    def plain(self) -> Int:\n        return self.entry.total(self.step)\n\n    def doubled(self) -> Int:\n        return self.step * 2\n\n    def called(self) -> Int:\n        return self.entry.total(self.doubled())\n\n\ndef main():\n    var ledger = Ledger[Counter](Counter(2))\n    print(ledger.sum(), ledger.plain(), ledger.called())\n",
        "5 4 6\n",
    );
}

#[test]
fn template_method_generic_witness_rivals_run() {
    // Rivals with binders of their own — inside `List[U]`, a `DType`
    // binder of `Scalar[dt]`, a bare binder a literal could bind — do not
    // compete with the member witnessing the requirement.
    assert_entry_output(
        "trait Tally:\n    def total(self, by: Int) -> Int:\n        ...\n\n\nstruct Counter(Copyable, Deinitable, Movable, Tally):\n    var count: Int\n\n    def __init__(out self, count: Int):\n        self.count = count\n\n    def total(self, by: Int) -> Int:\n        return self.count + by\n\n    def total[U: Copyable & Deinitable](self, by: List[U]) -> Int:\n        return -1\n\n    def total[dt: DType](self, by: Scalar[dt], scale: Int = 2) -> Int:\n        return -2\n\n    def total[U: Writable](self, by: U) -> Int:\n        return -3\n\n\nstruct Ledger[T: Copyable & Deinitable & Tally](Movable):\n    var entry: Self.T\n    var step: Int\n\n    def __init__(out self, var entry: Self.T):\n        self.entry = entry^\n        self.step = 2\n\n    def plain(self) -> Int:\n        return self.entry.total(self.step)\n\n    def literal(self) -> Int:\n        return self.entry.total(5)\n\n\ndef main():\n    var ledger = Ledger[Counter](Counter(2))\n    print(ledger.plain(), ledger.literal())\n",
        "4 7\n",
    );
}

#[test]
fn template_method_requirement_witness_beside_variadic_rivals_runs() {
    // The call is bound to the requirement, so the member witnessing it is
    // selected at every instance, and a variadic rival the recorded types
    // cannot rank does not compete.
    assert_entry_output(
        "trait Tally:\n    def total(self, by: Int) -> Int:\n        ...\n\n\nstruct Counter(Copyable, Deinitable, Movable, Tally):\n    var count: Int\n\n    def __init__(out self, count: Int):\n        self.count = count\n\n    def total(self, by: Int) -> Int:\n        return self.count + by\n\n    def total(self, by: Int, *more: Int) -> Int:\n        return -1\n\n    def total(self, *by: Float64) -> Int:\n        return -2\n\n\nstruct Ledger[T: Copyable & Deinitable & Tally](Movable):\n    var entry: Self.T\n    var step: Int\n\n    def __init__(out self, var entry: Self.T):\n        self.entry = entry^\n        self.step = 2\n\n    def plain(self) -> Int:\n        return self.entry.total(self.step)\n\n    def literal(self) -> Int:\n        return self.entry.total(5)\n\n\ndef main():\n    var ledger = Ledger[Counter](Counter(2))\n    print(ledger.plain(), ledger.literal())\n",
        "4 7\n",
    );
}

#[test]
fn template_method_requirement_witness_outranks_a_better_rival() {
    // The pinned Mojo binds `total(3)` to the requirement while it checks
    // the generic body, so the `Float64` witness runs even where an exact
    // `Int` rival, or a variadic one, would outrank it on the argument; a
    // clone check ranking the set again used to print `-1 -2`.
    assert_entry_output(
        "trait Tally:\n    def total(self, by: Float64) -> Int:\n        ...\n\n\nstruct Counter(Copyable, Deinitable, Movable, Tally):\n    var count: Int\n\n    def __init__(out self, count: Int):\n        self.count = count\n\n    def total(self, by: Float64) -> Int:\n        return self.count + 1\n\n    def total(self, by: Int) -> Int:\n        return -1\n\n\nstruct Tallies(Copyable, Deinitable, Movable, Tally):\n    var count: Int\n\n    def __init__(out self, count: Int):\n        self.count = count\n\n    def total(self, by: Float64) -> Int:\n        return self.count + 2\n\n    def total(self, *by: Int) -> Int:\n        return -2\n\n\nstruct Ledger[T: Copyable & Deinitable & Tally](Movable):\n    var entry: Self.T\n\n    def __init__(out self, var entry: Self.T):\n        self.entry = entry^\n\n    def literal(self) -> Int:\n        return self.entry.total(3)\n\n\ndef main():\n    print(Ledger[Counter](Counter(2)).literal(), Ledger[Tallies](Tallies(2)).literal())\n",
        "3 4\n",
    );
}

#[test]
fn template_method_builtin_requirement_witness_beside_generic_rival_runs() {
    // `Hashable`'s requirement names its witness: the `[H: Hasher]` member, never
    // the rival whose own binder sits inside `List[U]`, which the recorded
    // types cannot rank.
    assert_entry_output(
        "from std.hash import Hasher\n\n\n@fieldwise_init\nstruct Twin(Copyable, Deinitable, Hashable, Movable):\n    var x: Int\n\n    def __hash__[H: Hasher](self, mut hasher: H):\n        self.x.__hash__(hasher)\n\n    def __hash__[U: Copyable](self, mut hasher: List[U]):\n        pass\n\n\nstruct Holder[T: Copyable & Deinitable & Hashable](Hashable, Movable):\n    var item: Self.T\n\n    def __init__(out self, var item: Self.T):\n        self.item = item^\n\n    def __hash__[H: Hasher](self, mut hasher: H):\n        self.item.__hash__(hasher)\n\n\ndef main():\n    print(hash(Holder[Twin](Twin(3))) == hash(Twin(3)))\n    print(hash(Holder[Int](3)) == hash(Holder[Int](3)))\n",
        "True\nTrue\n",
    );
    // `Writable`'s `write_to` likewise, whether the template calls it
    // through the bound or writes into a `String`.
    assert_entry_output(
        "@fieldwise_init\nstruct Twin(Copyable, Deinitable, Movable, Writable):\n    var x: Int\n\n    def write_to(self, mut writer: Some[Writer]):\n        writer.write(\"T\", self.x)\n\n    def write_to[U: Copyable](self, mut writer: List[U]):\n        pass\n\n\nstruct Holder[T: Copyable & Deinitable & Writable](Movable, Writable):\n    var item: Self.T\n\n    def __init__(out self, var item: Self.T):\n        self.item = item^\n\n    def write_to(self, mut writer: Some[Writer]):\n        self.item.write_to(writer)\n\n    def show(self) -> String:\n        var text = String()\n        self.item.write_to(text)\n        return text\n\n\ndef main():\n    print(Holder[Twin](Twin(3)), Holder[Twin](Twin(5)).show())\n    print(Holder[Int](4), Holder[Int](6).show())\n",
        "T3 T5\n4 6\n",
    );
    // A generic struct's instance clones the whole overload set, so the
    // bound call names the witness's clone by its overload qualifier.
    assert_entry_output(
        "from std.hash import Hasher\n\n\n@fieldwise_init\nstruct Pair[T: Copyable & Deinitable & Hashable](Copyable, Deinitable, Hashable, Movable):\n    var x: Self.T\n\n    def __hash__[H: Hasher](self, mut hasher: H):\n        self.x.__hash__(hasher)\n\n    def __hash__[U: Copyable](self, mut hasher: List[U]):\n        pass\n\n\nstruct Holder[T: Copyable & Deinitable & Hashable](Hashable, Movable):\n    var item: Self.T\n\n    def __init__(out self, var item: Self.T):\n        self.item = item^\n\n    def __hash__[H: Hasher](self, mut hasher: H):\n        self.item.__hash__(hasher)\n\n\ndef main():\n    print(hash(Holder[Pair[Int]](Pair[Int](3))) == hash(Pair[Int](3)))\n    print(hash(Holder[Int](3)) == hash(Holder[Int](3)))\n",
        "True\nTrue\n",
    );
}

#[test]
fn template_def_with_a_scalar_local_keeps_the_symbolic_choice() {
    // A surviving trait-bound `def` with a scalar local binds its overload
    // once with `T` symbolic, so both calls run that overload rather than
    // one ranked again on a concrete argument.
    assert_eq!(
        run_source(include_str!(
            "../assets/ok/template_overload_binding_local.mojo"
        )),
        "2\n2\n"
    );
}

#[test]
fn template_def_with_a_value_local_keeps_the_symbolic_choice() {
    // A surviving trait-bound `def` holding a whole value of its parameter
    // type — a local copied from the parameter, transferred into another or
    // into the result, and handed by value to an overloaded direct call —
    // and one iterating a `List[T]` parameter bind their overloads once with
    // `T` symbolic, so every call runs that overload rather than one ranked
    // again.
    assert_eq!(
        run_source(include_str!("../assets/ok/template_def_value_local.mojo")),
        "2\n2\n2\n3\n2\n5\nk\n"
    );
}

#[test]
fn template_def_converting_argument_keeps_the_symbolic_choice() {
    // A direct call whose argument converts through an `@implicit`
    // constructor: the one selection of the callee stands for every call of
    // the trait-bound `counted` and the `comptime if`-keyed `keyed`.
    assert_eq!(
        run_source(include_str!(
            "../assets/ok/template_def_converting_argument.mojo"
        )),
        "6 6\n4 2\n"
    );
}

#[test]
fn generic_struct_method_reaches_instances_through_fields_and_self() {
    // `Outer[Int].size` reaches `Inner[Int].size` through a field, and
    // `twice` reaches `Outer[Int].size` through `self`: the elaborator
    // instantiates both receivers' methods.
    let source = "@fieldwise_init\nstruct Inner[T: Copyable & Movable & Deinitable](Copyable):\n    var item: Self.T\n    var count: Int\n\n    def size(self) -> Int:\n        return self.count\n\n@fieldwise_init\nstruct Outer[T: Copyable & Movable & Deinitable](Copyable):\n    var inner: Inner[Self.T]\n\n    def size(self) -> Int:\n        return self.inner.size()\n\n    def twice(self) -> Int:\n        return self.size() * 2\n\ndef main():\n    var a = Outer(Inner(7, 3))\n    var b = Outer(Inner(String(\"x\"), 5))\n    print(a.twice(), b.twice())\n";
    assert_entry_output(source, "6 10\n");
}

/// Assert that `source` prints `output` and that the template of each `def`
/// in `served` serves its calls: the program declares no clone of it. A
/// library `def` is named by its lowered name, which the imported package
/// declares.
fn assert_defs_served_by_template(source: &str, output: &str, served: &[&str]) {
    let compiler = Compiler::default();
    let compiled = compile_entry(&compiler, source);
    assert_eq!(compiler.execute(&compiled).expect("execute").output, output);
    let tables = compiled.checked().tables();
    let defs: Vec<&str> = tables
        .roots()
        .iter()
        .filter_map(|root| match &tables.statement(*root)?.op {
            mojito::checked::CheckedStmtOp::Def(def) => Some(def.name.as_str()),
            _ => None,
        })
        .collect();
    for template in served {
        assert!(
            defs.contains(template) || compiled.mir().declarations.function(template).is_some(),
            "{template} is declared: {defs:?}"
        );
        let clone = format!("{template}$y");
        assert!(
            defs.iter().all(|name| !name.starts_with(&clone)),
            "{template} mints no clone: {defs:?}"
        );
    }
    assert!(
        defs.iter()
            .all(|name| !name.contains("origin@") && !name.contains("origin#")),
        "no `def` clone names a place or an origin binder: {defs:?}"
    );
}

#[test]
fn bundled_def_over_loan_carrying_argument_keeps_its_template() {
    // A bundled generic `def` called with a loan-carrying type argument
    // (`alloc(Layout[Span[Int, origin_of(xs)]](...))`) is served by its
    // template, as a user function's call is. `first_or` iterates its
    // parameter in place, and the step it resolves copies the element out.
    // The list is a read parameter, so the pointer and the span written
    // through it do not alias.
    assert_defs_served_by_template(
        "from std.memory import Layout, dealloc\nfrom std.algorithms import first_or\n\ndef run(xs: List[Int]):\n    var a = alloc(Layout[Span[Int, origin_of(xs)]](count=2))\n    var p = a.unsafe_ptr()\n    p.unsafe_offset(0).unsafe_write(Span(xs))\n    print(len(p[0]))\n    dealloc(a^)\n    var l = List[Span[Int, origin_of(xs)]]()\n    l.append(Span(xs))\n    print(first_or(l, Span(xs))[2])\n    print(xs[0])\n\ndef main():\n    run([1, 2, 3])\n",
        "3\n3\n1\n",
        &[
            "__module$std$memory$alloc$alloc",
            "__module$std$memory$alloc$dealloc",
            "__module$std$algorithms$first_or",
        ],
    );
}

#[test]
fn unspelled_loan_carrying_type_argument_keeps_its_template() {
    // A loan-carrying type argument no runtime parameter spells
    // (`unsafe_alloc[Span[Int, origin_of(xs)]](n)`, a user `make[T](n)`)
    // leaves its call as written, on the template, whether the slot names a
    // caller place or an enclosing origin binder (`Span[Int, o]` in `def
    // slots[o: ImmOrigin]`).
    assert_defs_served_by_template(
        include_str!("../assets/ok/unspelled_loan_carrying_type_argument.mojo"),
        "3 6\n5\n4\n6\n",
        &["make", "slots"],
    );
}

#[test]
fn pointer_type_argument_keeps_its_template() {
    // A `Pointer` type argument naming a caller place binds no clone origin
    // binder on a `def`: the template serves every place of the shape.
    assert_defs_served_by_template(
        include_str!("../assets/ok/pointer_type_argument_clone_binder.mojo"),
        "1 2\n7 9\n11 13\n",
        &["__module$std$memory$alloc$alloc", "first"],
    );
}

#[test]
fn interior_pointer_type_argument_keeps_its_template() {
    // A `Pointer` type argument over an interior-projected place is served
    // by the template too, which the plain place's call shares.
    assert_defs_served_by_template(
        include_str!("../assets/ok/pointer_type_argument_interior_clone_binder.mojo"),
        "3 4 5 4\n30 50\n",
        &["first"],
    );
}

#[test]
fn receiver_origin_iterator_argument_keeps_its_template() {
    // An iterator recorded with its method's receiver origin
    // (`l.__iter__()` over a loan-carrying list) is a loan-carrying
    // argument: `next` and a user generic `def` are served by their
    // templates, and the `__next__` they dispatch copies the element out of
    // the reference the list iterator returns.
    assert_defs_served_by_template(
        include_str!("../assets/ok/receiver_origin_iterator_argument.mojo"),
        "3 4\n6\n5\n",
        &["__module$std$iter$next", "advance"],
    );
}

#[test]
fn def_over_loan_carrying_argument_is_served_by_its_template() {
    // A `def` that stores a copy of its argument publishes the stored type,
    // which the call closes with its own bindings, so the list borrows `xs`
    // with no clone to record it. A method with a parameter of its own is
    // closed the same way, and an instance only the `def`'s body names
    // (`Box[T]`) is requested from the template's checked types.
    assert_defs_served_by_template(
        include_str!("../assets/ok/template_served_def_loan_carrying_argument.mojo"),
        "1 2\n6\n1 1 7\n11\n",
        &["keep", "dup", "feed", "wrap"],
    );
}

#[test]
fn closed_def_call_is_served_by_its_template() {
    // Every closed call of a plain trait-bound `def` keeps the template,
    // inferred or explicit, and a type argument no runtime parameter or
    // result spells (`bytes[Int]()`) binds from the arguments the call
    // records. A `def` whose body applies a tuple over its parameter
    // (`Tuple[Int, T]`) still clones.
    assert_defs_served_by_template(
        include_str!("../assets/ok/template_served_def_closed_call.mojo"),
        "3\n3\nhi\n0 8 8\n4 7\n2 8\n9\ncaught checked failed\nmoved\n5\n5\n11\n11\nt\n12\n",
        &[
            "show",
            "make",
            "bytes",
            "padded",
            "checked",
            "pass_through",
            "twice",
        ],
    );
}

#[test]
fn keyed_def_over_loan_carrying_argument_is_template_served() {
    // A `def` whose body reaches a `comptime if`-keyed `def` is served by its
    // template at a loan-carrying argument, as the keyed `def` is: the
    // elaborator decides the condition per instance.
    let source = "def inner[T: Copyable & Deinitable](value: T) -> Int:\n    comptime if conforms_to(T, Hashable):\n        return 1\n    else:\n        return 2\n\n\ndef outer[T: Copyable & Deinitable](value: T) -> Int:\n    return inner(value)\n\n\ndef main():\n    var xs: List[Int] = [7, 8, 9]\n    var p: Pointer[List[Int], ImmOrigin(origin_of(xs))] = Pointer(to=xs)\n    print(outer(p), outer(3))\n";
    let compiler = Compiler::default();
    let compiled = compile_entry(&compiler, source);
    assert_eq!(
        compiler.execute(&compiled).expect("execute").output,
        "2 1\n"
    );
}

#[test]
fn template_symbolic_store_keeps_a_latent_transfer_for_its_instances() {
    // `self.item = value^` over a symbolic `T` names no loan in the
    // template, whose summary carries the stored type. Neither instance
    // clones `put`: the call on the loan-carrying one closes the type and
    // `c` borrows the lists it names, and the plain-data one records
    // nothing. The lists are read parameters, so the cell and the span put
    // into it do not alias.
    assert_entry_output(
        "struct Cell[T: Copyable & Deinitable](Movable):\n    var item: Self.T\n\n    def __init__(out self, var first: Self.T):\n        self.item = first^\n\n    def put(mut self, var value: Self.T):\n        self.item = value^\n\n\ndef run(xs: List[Int], ys: List[Int]):\n    var c = Cell[Span[Int, origin_of(xs, ys)]](Span(ys))\n    var n = Cell[Int](1)\n    c.put(Span(xs))\n    n.put(2)\n    print(len(c.item), c.item[1], n.item)\n\n\ndef main():\n    run([1, 2, 3], [4, 5, 6])\n",
        "3 2 2\n",
    );
}

#[test]
fn loan_carrying_instance_runs() {
    // An instance over a loan-carrying argument runs the method checked with
    // the struct's parameter symbolic: the summary's carried source records
    // the loan, so each pointee outlives its last naming.
    let compiler = Compiler::default();
    let compiled = compile_entry(
        &compiler,
        include_str!("../assets/ok/template_served_loan_carrying_instance.mojo"),
    );
    assert_eq!(
        compiler.execute(&compiled).expect("execute").output,
        "1 2\n1 5\n2 9\n0\n1 3\n"
    );
}

#[test]
fn transfer_replay_method_runs_per_instance() {
    // A method whose body replays a callee's transfer summary is checked
    // once, with the struct's parameter symbolic, and runs at each
    // plain-data instance.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            &std::fs::read_to_string("assets/ok/template_method_transfer_replay.mojo")
                .expect("read the fixture"),
            std::path::Path::new("assets/ok/template_method_transfer_replay.mojo"),
        )
        .expect("compile");
    let execution = compiler.execute(&program).expect("execute");
    assert_eq!(execution.output, "2 2 2 x\n");
}

/// The text with every binding identity (`$v12`, `$comprow$12`) and
/// synthesized name (`$with12_mgr`) renumbered by first appearance: a body
/// carried from an earlier pass keeps the identities it was given there,
/// and a synthesized name counts process-wide, which only the numbering
/// shows.
fn renumber_binding_identities(text: &str) -> String {
    let mut names = std::collections::HashMap::new();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(dollar) = rest.find('$') {
        let (before, tail) = rest.split_at(dollar);
        out.push_str(before);
        let tag = tail[1..]
            .bytes()
            .take_while(u8::is_ascii_alphabetic)
            .count();
        let digits = &tail[1 + tag..];
        let count = digits.bytes().take_while(u8::is_ascii_digit).count();
        if count == 0 {
            out.push('$');
            rest = &tail[1..];
            continue;
        }
        let prefix_len = tail.len() - digits.len();
        let (number, after) = digits.split_at(count);
        let next = names.len();
        let canonical = *names.entry(number.to_string()).or_insert(next);
        out.push_str(&tail[..prefix_len]);
        out.push_str(&canonical.to_string());
        rest = after;
    }
    out.push_str(rest);
    out
}

#[test]
fn body_fact_carry_over_lowers_the_same_program() {
    // A body whose inputs are unchanged since the previous checker pass
    // takes that pass's facts instead of being inferred again. The program
    // lowered with carry-over must be the one lowered without, up to the
    // numbering of binding identities, and both must run alike.
    for fixture in [
        "closures.mojo",
        "nested_comprehensions.mojo",
        "dict_methods_growth.mojo",
        "with_multiple_dependent.mojo",
    ] {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets/ok")
            .join(fixture);
        let carrying = Compiler::default();
        let carried = carrying
            .compile_path(&path)
            .unwrap_or_else(|error| panic!("{fixture} with carry-over: {error}"));
        let inferring = Compiler::default().with_body_fact_reuse(false);
        let inferred = inferring
            .compile_path(&path)
            .unwrap_or_else(|error| panic!("{fixture} without carry-over: {error}"));
        assert_eq!(
            renumber_binding_identities(&carried.emit_mir().expect("emit")),
            renumber_binding_identities(&inferred.emit_mir().expect("emit")),
            "{fixture}: the lowered program differs"
        );
        assert_eq!(
            carrying.execute(&carried).expect("execute").output,
            inferring.execute(&inferred).expect("execute").output,
            "{fixture}: the output differs"
        );
    }
}

#[test]
fn template_nested_def_forms_run() {
    // A nested `def` over the struct parameter's type, with a capture-all
    // default, a `ref`, transferred, or `self` capture, or a nested `def` of
    // its own, keeps its declaration's facts in the recipe.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_nested_def_forms.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(
        &source,
        "5 w\n6 f\n7 p\n2 4\n5 8\n57 60\n6 7\n4 5\n5 8\n10 14\n7 9\n22 24\n",
    );
}

#[test]
fn template_nested_def_conventions_run() {
    // A nested `def` with a `var`, `mut`, or `ref` parameter, a default, or
    // `raises` keeps its declaration's facts in the recipe.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_nested_def_conventions.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(&source, "5 w\n6 7\n6 8\n30 39\n4 5\n2 3\n3 v\n3 h\n-3 12\n");
}

#[test]
fn template_nested_def_defaults_run() {
    // A nested `def` with a literal whole-value default, a typed `raises`,
    // or an `out` parameter keeps its declaration's facts in the recipe.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_nested_def_defaults.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(&source, "-+ -+\n6 8\n-3 2\n4 5\n5 6\n1 1\n");
}

#[test]
fn template_nested_def_constructed_default_runs() {
    // A nested `def` whose default constructs a declared struct keeps the
    // construction's facts in the recipe; a call leaving the argument out
    // runs the lowered default function.
    let source = "@fieldwise_init\nstruct Pair(ImplicitlyCopyable, Movable):\n    var a: Int\n    var b: Int\n\n\nstruct Shelf[T: Copyable & Deinitable](Movable):\n    var bias: Int\n\n    def __init__(out self, bias: Int):\n        self.bias = bias\n\n    def joined(self, k: Int) -> String:\n        def join(x: Int, sep: String = String(\"-\")) -> String:\n            return sep\n\n        return join(k, \"+\") + join(k)\n\n    def spanned(self, k: Int) -> Int:\n        def span(x: Int, p: Pair = Pair(1, 2)) -> Int:\n            return x\n\n        return span(k) + span(k, Pair(10, 20))\n\n\ndef main():\n    print(Shelf[Int](1).joined(3), Shelf[String](1).joined(4))\n    print(Shelf[Int](1).spanned(3), Shelf[String](1).spanned(4))\n";
    assert_entry_output(source, "+- +-\n6 8\n");
}

#[test]
fn template_nested_def_struct_parameter_field_runs() {
    // A nested `def`'s read parameter holding a struct, closed or of the
    // struct parameter's type, has its fields read and its methods called
    // where it lies.
    let source = "@fieldwise_init\nstruct Pair(ImplicitlyCopyable, Movable):\n    var a: Int\n    var b: Int\n\n    def total(self) -> Int:\n        return self.a + self.b\n\n\n@fieldwise_init\nstruct Box[T: Copyable & Deinitable](Copyable, Movable):\n    var item: Self.T\n    var n: Int\n\n\nstruct Shelf[T: Copyable & Deinitable](Movable):\n    var bias: Int\n\n    def __init__(out self, bias: Int):\n        self.bias = bias\n\n    def summed(self, k: Int, p: Pair) -> Int:\n        def f(x: Int, q: Pair) -> Int:\n            return x + q.a + q.total()\n\n        return f(k, p) + f(k, Pair(10, 20))\n\n    def counted(self, b: Box[Self.T]) -> Int:\n        def g(c: Box[Self.T]) -> Int:\n            return c.n + 1\n\n        return g(b)\n\n\ndef main():\n    print(Shelf[Int](1).summed(3, Pair(1, 2)), Shelf[String](1).summed(4, Pair(1, 2)))\n    print(Shelf[Int](1).counted(Box[Int](5, 6)), Shelf[String](1).counted(Box[String](\"s\", 7)))\n";
    assert_entry_output(source, "50 52\n7 8\n");
}

#[test]
fn template_stringify_scalar_parameter_runs() {
    // `String(k)` of a closed-scalar parameter, in a method or a nested
    // `def`, routes to the stringify builtin as any other closed value does.
    let source = "struct Shelf[T: Copyable & Deinitable](Movable):\n    var bias: Int\n\n    def __init__(out self, bias: Int):\n        self.bias = bias\n\n    def named(self, k: Int) -> String:\n        return String(k) + String(self.bias)\n\n    def joined(self, sep: String, k: Int) -> String:\n        def f(sep: String, x: Int) -> String:\n            return sep + String(x)\n\n        return f(sep, k)\n\n\ndef main():\n    print(Shelf[Int](1).named(3), Shelf[String](1).named(4))\n    print(Shelf[Int](1).joined(\",\", 3), Shelf[String](1).joined(\";\", 4))\n";
    assert_entry_output(source, "31 41\n,3 ;4\n");
}

#[test]
fn template_generic_static_call_runs() {
    // A generic struct's static solves the struct's parameters at the
    // instance's types and records nothing naming the clone it retargets to.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_generic_static_call.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(&source, "20 30\n7 7\n4 5\n3 x\n3 x\n3 x\n3 x\n");
}

#[test]
fn template_generic_static_shapes_run() {
    // A generic struct's static with an availability condition, a `ref` or
    // `mut` parameter, a read-only pack, or binders of its own derives; the
    // last calls the static's template.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_generic_static_shapes.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(
        &source,
        "14 14\n3 x\n4 3 y x\n9 z\n6 6\n3 3 0 0\n5\n5\n1 1\n",
    );
}

#[test]
fn template_applied_overloaded_static_runs() {
    // A generic struct's static with binders of its own, spelled with
    // explicit compile-time arguments or ranked from an overload family one
    // of whose members declares binders, is instantiated per call. A string
    // literal bound to the static's own binder, inferred or spelled, binds
    // as the one check binds it.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_applied_overloaded_static.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(
        &source,
        "6 6\n6 6\n5\n5\n1 1\n7\n7\n1 1\ns\ns\n1 1\nt\nt\n1 1\n11 11\n6 6\n",
    );
}

#[test]
fn template_overloaded_generic_static_call_runs() {
    // An overloaded static of a generic struct whose members differ only in
    // closed parameter types ranks the template's member at every instance:
    // a spelled receiver retargets to the instance's clone of it.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_overloaded_generic_static_call.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(&source, "3 x\n3 x\n6 7\n5 6\n3 x\n3 x\n");
}

#[test]
fn template_overloaded_static_on_a_parameter_type_runs() {
    // Members differing in a parameter of the struct's parameter type: each
    // instance calls its own clone of the member the template ranked.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_overloaded_parameter_typed_static.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(&source, "1 1\n1 1\n2 2\n");
}

#[test]
fn template_overloaded_static_keeps_the_template_member_at_every_instance() {
    // At `T = Float64` both members take a `Float64`: the instance has no
    // clone of the family and calls the erased member the template ranked.
    // At `T = Int` the instance's own types would rank the other member best.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_collapsed_static_overload.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(&source, "1 1\n1 2 2\n2\n");
}

#[test]
fn template_string_literal_argument_runs() {
    // A string literal handed to a method's `StringSpan` or `String`
    // parameter converts by its syntax and the callee's declared parameter.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_string_literal_argument.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(&source, "4 3\n-1 2 True True\n2 1\n2 1 a-b-a! cab!\n4 4\n");
}

#[test]
fn template_defaulted_argument_runs() {
    // A method call leaving a defaulted parameter to its default records
    // only the omitted slot: the callee evaluates its own default.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_defaulted_argument.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(
        &source,
        "-1 2 False True\na-b! cab! a-b!! cab!!\n24 12 4 4\n",
    );
}

#[test]
fn template_bound_defaulted_argument_runs() {
    // A call through a bound leaving a defaulted parameter of the requirement
    // to its default records only the omitted slot when every witness
    // declares the requirement's default alike; keywords out of parameter
    // order keep their source order at the boundary.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_bound_defaulted_argument.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(
        &source,
        "x7 x4 x6 x7\nxabababababab xababab xababababab xabababababab\n",
    );
}

#[test]
fn template_bound_value_argument_runs() {
    // A string literal or a named value of a closed non-scalar type handed
    // by value through a bound is a temporary or a place read where it
    // lies, whatever the witness; so is a string requirement default the
    // call takes from the requirement's declaration for a witness declaring
    // another.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_bound_value_argument.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(
        &source,
        "y5 z4 w3 p2 t3 x3\nyabababab zababab wabab pab tabab xabab\n",
    );
}

#[test]
fn template_bound_self_argument_runs() {
    // A value of a struct parameter's type handed by value to a
    // requirement parameter typed `Self` or by the requirement's own binder:
    // a borrowed place read where it lies, an owned temporary, a transferred
    // local, or an implicit copy the template recorded, whatever the witness.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_bound_self_argument.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(
        &source,
        "7 3 7 10 10 2.w 2.q\n5 3 5 10 10 ab-7 ab-9\n12 18\n",
    );
}

#[test]
fn template_bound_binder_result_runs() {
    // A call through a bound whose result is typed by the requirement's own
    // binder, inferred from a by-value argument: the result is the
    // argument's type in every instance.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_bound_binder_result.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(&source, "w 7\nw w q\n7 7 9\n");
}

#[test]
fn template_stringify_parameter_value_runs() {
    // `String(value)` of a named value of a struct parameter's type: each
    // instance writes a numeric or `Bool` value itself and any other value
    // through its `Writable` conformance, read where it lies.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_stringify_parameter_value.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(
        &source,
        "3 3 4 1\nTrue True False 4\nab ab c 2\n#7 #7 #12 2\n",
    );
}

#[test]
fn template_print_parameter_temporary_runs() {
    // `print` of a temporary of a struct parameter's type, a bound builtin's
    // copy or a call through a bound typed by the requirement's binder: the
    // temporary is unconsumed by its syntax, and each instance proves it
    // `Writable` at its own type.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_print_parameter_temporary.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(
        &source,
        "3\nTrue\nab\n#7\n3\nTrue\nab\n#7\nw = 3 3\nw = True True\nw = ab ab\nw = #7 #7\n3\nTrue\nab\n#7\n4 4\nFalse False\nc c\n#12 #12\n",
    );
}

#[test]
fn template_print_keywords_run() {
    // `print` with `sep`, `end`, or `flush`: a literal, a closed scalar, or a
    // `String` read where it lies, each keyword typed by its own spelling;
    // the `def` and method templates serve every call.
    assert_entry_output(
        include_str!("../assets/ok/template_print_keywords.mojo"),
        "3, 3\n3|\ndone\ns+s\ns|\ndone\n1 1\n4 - 4\nq - q\n4 <\nq <\n4/7/4;\nq::7::q;\nw 4\nw q\n",
    );
}

#[test]
fn template_print_call_keywords_run() {
    // `print` with a call result as `sep`, `end`, or `file`: the keyword's
    // type never mentions a parameter, so the `def` and method templates
    // build and drop the same temporary for every call.
    assert_entry_output(
        include_str!("../assets/ok/template_print_call_keywords.mojo"),
        "3-3\n35\ndone\ns-s\ns6\ndone\n1 1\n4 = 4\nq = q\n47 <\nq8 <\nw:4\nw:q\n",
    );
}

#[test]
fn template_bound_display_argument_runs() {
    // A collection or tuple display, a leading-dot or spelled static call,
    // or a construction handed by value through a bound to a closed
    // parameter type builds the same temporary whatever the witness.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_bound_display_argument.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(
        &source,
        "13 13 22 10\n2 6 6 0\n13 13 17 12\n4 6 4 2\n13 14 18\n6 8 20\n",
    );
}

#[test]
fn witness_default_differing_from_requirement_runs_the_requirements() {
    // A call through a bound runs the requirement's default where a witness
    // declares another or none, spelled at the call, at every instance.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/witness_default_differs_from_requirement.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(
        &source,
        "11\n11\n51\n108\n10\n-104\n110\n-93\n36\n11\n1003\n",
    );
}

#[test]
fn template_field_of_field_runs() {
    // A field of a `self` field holding a struct, and a field of a struct
    // parameter, is read and written at the same path under every instance.
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/template_method_field_of_field.mojo");
    let source = std::fs::read_to_string(path).expect("fixture");
    assert_entry_output(&source, "10 20\n12 23\n20 40\n5 6 25 46\n1 s\n8 10\n6 8\n");
}

#[test]
fn ctfe_subprogram_hasher_leaves_run() {
    // A compile-time `hash` runs the hasher's `_update_with_simd` in its
    // VM-CTFE subprogram, its dtype and width read off the leaf.
    let compiler = Compiler::default();
    let program = compile_entry(&compiler, include_str!("../assets/ok/comptime_hash.mojo"));
    compiler.execute(&program).expect("execute");
}

#[test]
fn the_bundled_library_is_imported_from_its_compiled_package() {
    // The library's bodies were checked and lowered when its package was
    // built: the program's own MIR holds only its own functions, and the
    // run matches compiling the library from source.
    let source = "def main() raises:\n    var xs: List[Int] = [3, 1, 2]\n    var d = Dict[String, Int]()\n    d[\"a\"] = len(xs)\n    print(xs[0], d[\"a\"], String(\"x\") + \"y\")\n";
    let entry = std::path::Path::new("imported_library.mojo");
    let importing = Compiler::default().with_std_package(true);
    let imported = importing.compile_source(source, entry).expect("compile");
    assert!(imported.imported_package().is_some());
    let own: Vec<&str> = imported
        .mir()
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(own, ["main", "__toplevel__"]);
    let checking = Compiler::default().with_std_package(false);
    let checked = checking.compile_source(source, entry).expect("compile");
    assert!(checked.imported_package().is_none());
    assert_eq!(
        importing.execute(&imported).expect("execute").output,
        checking.execute(&checked).expect("execute").output,
    );
}

#[test]
fn a_package_function_is_a_value_in_an_importer() {
    // An importer's check keeps the package's overload sets, so a package
    // function read as a value lowers to that function.
    let source = "from std.algorithms import next_pow2\n\ndef apply(f: def(Int) thin -> Int, x: Int) -> Int:\n    return f(x)\n\ndef main():\n    var g = next_pow2\n    print(g(9))\n    print(apply(next_pow2, 5))\n";
    let entry = std::path::Path::new("package_function_value.mojo");
    let importing = Compiler::default().with_std_package(true);
    let imported = importing.compile_source(source, entry).expect("compile");
    assert!(imported.imported_package().is_some());
    assert_eq!(
        importing.execute(&imported).expect("execute").output,
        "16\n8\n"
    );
}

#[test]
fn an_importer_answers_no_package_struct_conformance_again() {
    // The importer's check answers only its own struct, and only its
    // declared conformances and lifecycle rows: a package struct's
    // conformance to the importer's trait is decided from the struct's
    // declared conformances when the clause asks it.
    let source = "trait Greeter:\n    def greet(self) -> String:\n        ...\n\n\n@fieldwise_init\nstruct Hi(Copyable, Greeter, Movable):\n    var n: Int\n\n    def greet(self) -> String:\n        return \"hi\"\n\n\ndef pick[T: AnyType]() -> String:\n    comptime if conforms_to(T, Greeter):\n        return \"greeter\"\n    else:\n        return \"plain\"\n\n\ndef main():\n    print(pick[Hi]())\n    print(pick[List[Int]]())\n";
    let entry = std::path::Path::new("importer_conformances.mojo");
    let importing = Compiler::default().with_std_package(true);
    let imported = importing.compile_source(source, entry).expect("compile");
    assert!(imported.imported_package().is_some());
    let conformances = imported.checked().conformances();
    let answered: Vec<&str> = conformances.structs.keys().map(String::as_str).collect();
    assert_eq!(answered, ["Hi"]);
    let declared: Vec<&str> = conformances.declared["Hi"]
        .iter()
        .map(|row| row.trait_name.as_str())
        .collect();
    assert_eq!(declared, ["Copyable", "Greeter", "Movable"]);
    assert!(
        conformances.structs["Hi"]
            .iter()
            .all(|row| mojito::conformance::LIFECYCLE_TRAITS.contains(&row.trait_name.as_str()))
    );
    assert_eq!(
        importing.execute(&imported).expect("execute").output,
        "greeter\nplain\n"
    );
}

#[test]
fn a_package_reads_back_to_the_bytes_it_was_written_as() {
    use mojito::checked_package::{
        DeclarationRecords, DeclaringModules, InterfaceTable, PackagedModule,
    };
    use mojito::mir::text::package::{
        LibraryRoot, PackageBytes, PackageHeader, read_package, write_package,
    };
    let source = "def main():\n    var xs: List[Int] = [1]\n    print(len(xs))\n";
    let entry = std::path::Path::new("/probe/main.mojo");
    let compiled = Compiler::default()
        .with_std_package(false)
        .compile_source(source, entry)
        .expect("compile");
    let elaborated =
        mojito::elaborate(mojito::link_source(source, entry).expect("link")).expect("elaborate");
    // A package's bodies are its units, which only a package build makes
    // (`package::packaged_units`): this one holds its struct and trait
    // declarations and its module table alone.
    let mut program = compiled.drop_elaborated_mir().clone();
    program.functions.clear();
    program.declarations.functions.clear();
    let program = &program;
    // Every declaration's record, opened as a package build's check opens
    // it: under its declaring module, holding the traits it declares. Each
    // module's row holds a link record the container does not read.
    let records = || {
        let declaring = DeclaringModules::of(&elaborated).expect("one module per name");
        let paths: std::collections::BTreeSet<&String> = declaring.modules().collect();
        let mut records = DeclarationRecords {
            modules: paths
                .into_iter()
                .map(|path| PackagedModule {
                    name: path.clone(),
                    canonical: path.clone(),
                    path: path.clone(),
                    link: vec![0, 10, 255, 10],
                })
                .collect(),
            ..DeclarationRecords::default()
        };
        for name in program
            .declarations
            .traits
            .iter()
            .map(|declared| &declared.name)
        {
            let declaration = declaring.declaration_of(name).expect("a declared trait");
            records
                .declarations
                .entry(declaration.to_string())
                .or_insert_with(|| mojito::checked_package::DeclarationRecord {
                    module: declaring.module(declaration).expect("declared").to_string(),
                    ..Default::default()
                })
                .keys
                .push((InterfaceTable::Traits, name.clone()));
        }
        records.declaring = declaring;
        for declaration in &program.declarations.structs {
            records.place_struct(declaration.clone()).expect("placed");
        }
        for declaration in &program.declarations.functions {
            records.place_function(declaration.clone()).expect("placed");
        }
        for declaration in &program.declarations.traits {
            records.place_trait(declaration.clone()).expect("placed");
        }
        records
    };
    let header = PackageHeader {
        package: "probe".to_string(),
        compiler: "test".to_string(),
    };
    // The modules span the probe and the bundled library, so the root is
    // the file system's: every path is named relative to `/`.
    let root = LibraryRoot {
        stamped: String::new(),
        canonical: String::new(),
    };
    let modules = records().modules;
    let bytes = write_package(&header, &root, program, &[], || Ok(records())).expect("write");
    let package = read_package(PackageBytes::Owned(bytes.clone()), &root).expect("read");
    assert!(!modules.is_empty());
    assert_eq!(package.declarations.modules().len(), modules.len());
    for (position, (read, written)) in package.declarations.modules().zip(&modules).enumerate() {
        assert_eq!(
            (read.name, read.path),
            (written.name.as_str(), written.path.as_str())
        );
        assert_eq!(
            package.declarations.link_record(position),
            Some(written.link.as_slice())
        );
    }
    assert_eq!(package.header, header);
    assert_eq!(package.bodies.materialized(), 0, "bodies decode on demand");
    assert_eq!(
        package.declarations.decoded(),
        0,
        "declarations decode on demand"
    );
    let again = mojito::mir::MirProgram {
        functions: package.bodies.all(),
        declarations: mojito::mir::MirDeclarations::of_package(std::sync::Arc::clone(
            &package.declarations,
        ))
        .materialized(),
        invariant_errors: Vec::new(),
    };
    assert!(package.bodies.failures().is_empty());
    assert!(package.declarations.failures().is_empty());
    assert_eq!(
        write_package(&header, &root, &again, &[], || Ok(records())).expect("rewrite"),
        bytes
    );
    let truncated = bytes[..bytes.len() - 4].to_vec();
    assert!(read_package(PackageBytes::Owned(truncated), &root).is_err());
}

#[test]
fn elaboration_counts_name_generators_and_their_instances() {
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "struct Box[T: Copyable & Deinitable](Movable):\n    var v: Self.T\n    @no_inline\n    def __init__(out self, v: Self.T):\n        self.v = v.copy()\n    @no_inline\n    def get(self) -> Self.T:\n        return self.v.copy()\n\n@no_inline\ndef twice[T: Copyable & Deinitable](x: T) -> T:\n    return x.copy()\n\ndef main():\n    var a = Box[Int](1)\n    var b = Box[Int](2)\n    print(twice(a.get()) + twice(b.get()))\n    print(twice(String(\"s\")))\n",
            std::path::Path::new("/tmp/mojito_elaboration_counts.mojo"),
        )
        .expect("compile the generators");
    let concrete = program.concrete_mir().expect("elaborate");
    let counts = &concrete.counts;
    let output = |name: &str| {
        concrete
            .program
            .functions
            .iter()
            .find(|(function, _)| function == name)
            .map_or_else(
                || panic!("no concrete `{name}`"),
                |(_, function)| function.instruction_count(),
            )
    };
    let row = |template: &str| {
        counts
            .generators
            .iter()
            .find(|row| row.template == template)
            .unwrap_or_else(|| panic!("no generator `{template}`: {counts:?}"))
    };
    let twice = row("twice");
    assert_eq!(twice.instances, 2);
    let template = program
        .elaborated_mir()
        .functions
        .iter()
        .find(|(name, _)| name == "twice")
        .map(|(_, function)| function.instruction_count());
    assert_eq!(Some(twice.template_instructions), template);
    assert_eq!(
        twice.instance_instructions,
        output("twice$mono$TInt") + output("twice$mono$TString")
    );
    let get = row("Box.get");
    assert_eq!(get.instances, 1);
    assert_eq!(get.instance_instructions, output("Box$mono$TInt.get"));
    assert!(
        counts.generators.iter().all(|row| row.template != "main"),
        "a plain function is not a generator: {counts:?}"
    );
    assert_eq!(
        counts.concrete_instructions,
        concrete
            .program
            .functions
            .iter()
            .map(|(_, function)| function.instruction_count())
            .sum::<usize>()
    );
    assert!(counts.generator_instances() < concrete.program.functions.len());
}

#[test]
fn unread_parameters_leave_the_instance_key() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/unused_parameter_instances.mojo");
    let program = Compiler::default()
        .compile_path(&path)
        .expect("compile the fixture");
    let concrete = program.concrete_mir().expect("elaborate");
    let instances = |template: &str| {
        concrete
            .counts
            .generators
            .iter()
            .find(|row| row.template == template)
            .map_or(0, |row| row.instances)
    };
    for (template, count) in [
        ("constant", 1),
        ("add_k", 1),
        ("Box.get", 1),
        ("dead_read", 1),
        ("default_only", 1),
        ("nested_read", 2),
    ] {
        assert_eq!(instances(template), count, "instances of `{template}`");
    }
    let names: Vec<&str> = concrete
        .program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    for name in ["constant$mono", "add_k$mono$V1", "Box$mono$V3.get$mono"] {
        assert!(names.contains(&name), "no concrete `{name}`: {names:?}");
    }
}

#[test]
fn nested_generic_own_parameters_leave_the_instance_key() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/nested_generic_unread_own_instances.mojo");
    let program = Compiler::default()
        .compile_path(&path)
        .expect("compile the fixture");
    let concrete = program.concrete_mir().expect("elaborate");
    let instances = |template: &str| {
        concrete
            .counts
            .generators
            .iter()
            .find(|row| row.template == template)
            .map_or(0, |row| row.instances)
    };
    for (template, count) in [
        ("ignores$inner", 1),
        ("reads$inner", 2),
        ("forwards", 1),
        ("forwards$inner", 1),
        ("reads_outer$inner", 2),
        ("through_leaf$inner", 1),
        ("through_keeper$inner", 2),
        ("deeper$inner", 2),
        ("typed$inner", 1),
        ("defaulted$inner", 1),
        ("keyword$inner", 1),
    ] {
        assert_eq!(instances(template), count, "instances of `{template}`");
    }
}

#[test]
fn comptime_for_nested_unread_binders_leave_the_instance_key() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/comptime_for_nested_unread_instances.mojo");
    let program = Compiler::default()
        .compile_path(&path)
        .expect("compile the fixture");
    // The elaborator's own instances, before `eliminate-duplicate-functions`
    // merges identical ones.
    let mir = program.elaborated_mir();
    let concrete = mojito::native::mono::specialize_importing(
        mir,
        program.imported_package().map(|package| &package.bodies),
        &mojito::mir::entry_roots(mir),
        mojito::native::target::NativeTarget::host().as_ref(),
    )
    .expect("elaborate");
    let instances = |template: &str| {
        concrete
            .counts
            .generators
            .iter()
            .find(|row| row.template == template)
            .map_or(0, |row| row.instances)
    };
    for (template, count) in [
        ("ignores", 1),
        ("ignores$inner", 1),
        ("reads_index$inner", 2),
        ("reads_outer", 2),
        ("reads_outer$inner", 2),
        ("generic_ignores$inner", 1),
        ("generic_reads_own$inner", 2),
        ("two_loops$inner", 2),
        ("valued$inner", 1),
        ("outer_loop$middle", 1),
        ("outer_loop$middle$leaf", 1),
        ("Counter.get", 1),
        ("Counter.get$bump", 1),
    ] {
        assert_eq!(instances(template), count, "instances of `{template}`");
    }
}

#[test]
fn comptime_for_nested_unused_arguments_leave_the_instance_key() {
    // `Arr` built by its fieldwise constructor, then by a written inlined
    // one.
    for fixture in [
        "assets/ok/comptime_for_nested_unused_argument_instances.mojo",
        "assets/ok/comptime_for_nested_inlined_constructor_instances.mojo",
    ] {
        comptime_for_nested_unused_arguments_leave(fixture);
    }
}

fn comptime_for_nested_unused_arguments_leave(fixture: &str) {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(fixture);
    let program = Compiler::default()
        .compile_path(&path)
        .expect("compile the fixture");
    // The elaborator's own instances, before `eliminate-duplicate-functions`
    // merges identical ones.
    let mir = program.elaborated_mir();
    let concrete = mojito::native::mono::specialize_importing(
        mir,
        program.imported_package().map(|package| &package.bodies),
        &mojito::mir::entry_roots(mir),
        mojito::native::target::NativeTarget::host().as_ref(),
    )
    .expect("elaborate");
    let instances = |template: &str| {
        concrete
            .counts
            .generators
            .iter()
            .find(|row| row.template == template)
            .map_or(0, |row| row.instances)
    };
    for (template, count) in [
        ("looped", 1),
        ("looped$inner$REMOVED$ARG", 1),
        ("indexed$inner$REMOVED$ARG", 1),
        ("generic$inner$REMOVED$ARG", 1),
        ("keyword", 1),
        ("keyword$inner$REMOVED$ARG", 1),
        ("reads_index$inner$REMOVED$ARG", 2),
    ] {
        assert_eq!(
            instances(template),
            count,
            "{fixture}: instances of `{template}`"
        );
    }
    let names: Vec<&str> = concrete
        .program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    for name in [
        "looped$inner$REMOVED$ARG$mono",
        "keyword$inner$REMOVED$ARG$mono",
        "valued$inner$REMOVED$ARG$mono",
    ] {
        assert!(
            names.contains(&name),
            "{fixture}: no concrete `{name}`: {names:?}"
        );
    }
}

#[test]
fn a_package_body_calls_its_callees_clone() {
    // `StringLiteral.split` calls `IntLiteral.__neg__`, whose receiver its
    // run removed: the package body's finish rewrites the call to name the
    // package's clone, its receiver spelled by type, as upstream's
    // `RemoveUnusedParams` rewrites a call of any generator the module
    // materialized, and `inline-parametric` then splices the clone.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def main():\n    var parts = \"a b  c\".split()\n    print(len(parts))\n",
            std::path::Path::new("/tmp/mojito_package_body_clone_call.mojo"),
        )
        .expect("compile the split");
    assert_eq!(compiler.execute(&program).expect("run").output, "3\n");
    let package = program.imported_package().expect("std");
    let bodies = &package.bodies;
    for (name, _) in bodies.functions_prefixed("StringLiteral.split") {
        let body = bodies.get(name).expect("the body finishes");
        assert!(bodies.findings(name).is_empty(), "{name} verifies");
        let calls = calls_in(&body.body);
        assert!(
            !calls
                .iter()
                .any(|(callee, _)| callee == "IntLiteral.__neg__"),
            "{name} calls `IntLiteral.__neg__` whole: {calls:?}"
        );
        assert!(
            !body
                .callee_removed_args
                .iter()
                .any(|(callee, _)| callee == "IntLiteral.__neg__"),
            "{name} forwards to the full generator's removed receiver"
        );
    }
    let clone = "IntLiteral.__neg__$REMOVED$ARG";
    assert!(bodies.contains(clone), "the package holds the clone");
    assert!(bodies.get(clone).is_some() && bodies.findings(clone).is_empty());
    assert!(
        !package
            .declarations
            .function(clone)
            .expect("the clone is declared")
            .has_receiver,
        "the clone takes no receiver"
    );
}

#[test]
fn a_program_call_names_the_package_clone() {
    // `byte_length` never reads its `self`: the program's call names the
    // package's clone, or splices it, and never the full generator.
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            "def main():\n    print(\"ab\".byte_length())\n",
            std::path::Path::new("/tmp/mojito_program_package_clone_call.mojo"),
        )
        .expect("compile the call");
    assert_eq!(compiler.execute(&program).expect("run").output, "2\n");
    let main = &program
        .elaborated_mir()
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main")
        .1;
    let calls = calls_in(&main.body);
    assert!(
        !calls
            .iter()
            .any(|(callee, _)| callee == "StringLiteral.byte_length"),
        "main calls the full generator: {calls:?}"
    );
}

/// The callee of each `call` and resolved method call in `block` and its
/// regions, and whether a `call` spells a receiver type.
fn calls_in(block: &mojito::mir::MirBlock) -> Vec<(String, bool)> {
    let mut calls = Vec::new();
    for instruction in &block.instrs {
        match &**instruction {
            mojito::mir::MirInstr::Call { func, receiver, .. } => {
                calls.push((func.0.to_string(), receiver.is_some()));
            }
            mojito::mir::MirInstr::MethodCall {
                resolved: Some(target),
                ..
            } => calls.push((target.to_string(), false)),
            _ => {}
        }
        for region in mojito::mir::instruction_regions(instruction) {
            calls.extend(calls_in(region));
        }
    }
    calls
}

#[test]
fn fieldwise_constructions_leave_the_instance_key() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/fieldwise_constructor_instances.mojo");
    let program = Compiler::default()
        .compile_path(&path)
        .expect("compile the fixture");
    // The elaborator's own instances, before `eliminate-duplicate-functions`
    // merges identical ones.
    let mir = program.elaborated_mir();
    let concrete = mojito::native::mono::specialize_importing(
        mir,
        program.imported_package().map(|package| &package.bodies),
        &mojito::mir::entry_roots(mir),
        mojito::native::target::NativeTarget::host().as_ref(),
    )
    .expect("elaborate");
    let instances = |template: &str| {
        concrete
            .counts
            .generators
            .iter()
            .find(|row| row.template == template)
            .map_or(0, |row| row.instances)
    };
    for (template, count) in [("mkf", 1), ("plain_nested", 1), ("plain_nested$inner", 1)] {
        assert_eq!(instances(template), count, "instances of `{template}`");
    }
}

#[test]
fn generic_struct_slots_leave_the_instance_key() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/generic_struct_slot_instances.mojo");
    let program = Compiler::default()
        .compile_path(&path)
        .expect("compile the fixture");
    // The elaborator's own instances, before `eliminate-duplicate-functions`
    // merges identical ones.
    let mir = program.elaborated_mir();
    let concrete = mojito::native::mono::specialize_importing(
        mir,
        program.imported_package().map(|package| &package.bodies),
        &mojito::mir::entry_roots(mir),
        mojito::native::target::NativeTarget::host().as_ref(),
    )
    .expect("elaborate");
    let instances = |template: &str| {
        concrete
            .counts
            .generators
            .iter()
            .find(|row| row.template == template)
            .map_or(0, |row| row.instances)
    };
    for (template, count) in [
        ("plain_nested", 1),
        ("plain_nested$inner", 1),
        ("outer_nested", 1),
        ("outer_nested$inner", 1),
        ("copied_nested", 1),
        ("copied_nested$inner", 1),
        ("lanes_sum", 2),
    ] {
        assert_eq!(instances(template), count, "instances of `{template}`");
    }
}

#[test]
fn nested_method_unread_owner_parameters_leave_the_instance_key() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/nested_method_unread_owner_instances.mojo");
    let program = Compiler::default()
        .compile_path(&path)
        .expect("compile the fixture");
    // The elaborator's own instances, before `eliminate-duplicate-functions`
    // merges identical ones.
    let mir = program.elaborated_mir();
    let concrete = mojito::native::mono::specialize_importing(
        mir,
        program.imported_package().map(|package| &package.bodies),
        &mojito::mir::entry_roots(mir),
        mojito::native::target::NativeTarget::host().as_ref(),
    )
    .expect("elaborate");
    let instances = |template: &str| {
        concrete
            .counts
            .generators
            .iter()
            .find(|row| row.template == template)
            .map_or(0, |row| row.instances)
    };
    for (template, count) in [
        ("Counter.get", 1),
        ("Counter.get$bump", 1),
        ("Counter.st", 1),
        ("Counter.st$bump", 2),
        ("Counter.loop_get", 1),
        ("Counter.loop_get$bump", 1),
        ("Counter.nested_reads", 2),
        ("Counter.nested_reads$bump", 2),
        ("Counter.method_reads", 2),
        ("Counter.method_reads$bump", 1),
        ("Counter.valued", 1),
        ("Counter.valued$bump", 1),
    ] {
        assert_eq!(instances(template), count, "instances of `{template}`");
    }
    let names: Vec<&str> = concrete
        .program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| name.starts_with("Counter"))
        .collect();
    for name in [
        "Counter.get$mono",
        "Counter.get$bump$mono",
        "Counter.st$mono",
        "Counter.st$bump$mono$V1",
        "Counter$mono$V1.nested_reads$bump",
        "Counter.method_reads$bump$mono",
    ] {
        assert!(names.contains(&name), "instance `{name}` among {names:?}");
    }
}

#[test]
fn static_method_unused_arguments_leave_the_instance_key() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/static_method_unused_argument_instances.mojo");
    let program = Compiler::default()
        .compile_path(&path)
        .expect("compile the fixture");
    let concrete = program.concrete_mir().expect("elaborate");
    let instances = |template: &str| {
        concrete
            .counts
            .generators
            .iter()
            .find(|row| row.template == template)
            .map_or(0, |row| row.instances)
    };
    for (template, count) in [
        ("S.st$REMOVED$ARG", 1),
        ("S.sk$REMOVED$ARG", 1),
        ("P.st$REMOVED$ARG", 1),
        ("S.used$REMOVED$ARG", 2),
    ] {
        assert_eq!(instances(template), count, "instances of `{template}`");
    }
    let names: Vec<&str> = concrete
        .program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    for name in ["S.st$REMOVED$ARG$mono", "P.st$REMOVED$ARG$mono"] {
        assert!(names.contains(&name), "no concrete `{name}`: {names:?}");
    }
}

#[test]
fn dunder_unused_arguments_leave_the_instance_key() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/dunder_unused_argument_instances.mojo");
    let program = Compiler::default()
        .compile_path(&path)
        .expect("compile the fixture");
    let concrete = program.concrete_mir().expect("elaborate");
    let instances = |template: &str| {
        concrete
            .counts
            .generators
            .iter()
            .find(|row| row.template == template)
            .map_or(0, |row| row.instances)
    };
    for (template, count) in [
        ("Grid.__add__$REMOVED$ARG", 1),
        ("Grid.__getitem__$REMOVED$ARG", 1),
        ("Cell.__getitem__$REMOVED$ARG", 1),
        ("Row.__getitem__$REMOVED$ARG", 1),
        ("Grid.__sub__", 2),
    ] {
        assert_eq!(instances(template), count, "instances of `{template}`");
    }
    let names: Vec<&str> = concrete
        .program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    for name in [
        "Grid.__add__$REMOVED$ARG$mono",
        "Grid.__getitem__$REMOVED$ARG$mono",
        "Cell.__getitem__$REMOVED$ARG$mono",
        "Row.__getitem__$REMOVED$ARG$mono",
    ] {
        assert!(names.contains(&name), "no concrete `{name}`: {names:?}");
    }
    // A subscript is the call of its accessor, which passes no operand for
    // the removed argument: the receiver and the index the body reads.
    let main = &concrete.program.functions[concrete
        .program
        .functions
        .iter()
        .position(|(name, _)| name == "main")
        .expect("main")]
    .1;
    let accessor_calls: Vec<(&str, usize)> = mojito::mir::nested_instructions(&main.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            mojito::mir::MirInstr::Call { func, args, .. }
                if func.0.as_str().contains(".__getitem__") =>
            {
                Some((func.0.as_str(), args.len()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        accessor_calls,
        [
            ("Grid.__getitem__$REMOVED$ARG$mono", 2),
            ("Grid.__getitem__$REMOVED$ARG$mono", 2),
            ("Cell.__getitem__$REMOVED$ARG$mono", 1),
            ("Cell.__getitem__$REMOVED$ARG$mono", 1),
            ("Row.__getitem__$REMOVED$ARG$mono", 1),
            ("Row.__getitem__$REMOVED$ARG$mono", 1),
        ],
        "each subscript calls its reduced accessor without the removed operand"
    );
}

#[test]
fn forwarded_parameters_leave_the_instance_key() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/forwarded_parameter_instances.mojo");
    let program = Compiler::default()
        .compile_path(&path)
        .expect("compile the fixture");
    let concrete = program.concrete_mir().expect("elaborate");
    let instances = |template: &str| {
        concrete
            .counts
            .generators
            .iter()
            .find(|row| row.template == template)
            .map_or(0, |row| row.instances)
    };
    for (template, count) in [
        ("leaf", 1),
        ("mid", 1),
        ("two_hop", 1),
        ("expr_fwd", 1),
        ("div_fwd", 1),
        ("div_outer", 1),
        ("div_kept", 1),
        ("static_div_fwd", 1),
        ("subscript_div_fwd", 1),
        ("dmid", 1),
        ("tmid", 1),
        ("method_fwd", 1),
        ("Holder.get", 1),
        ("subscript_fwd", 1),
        ("subscript_expr_fwd", 1),
        ("Grid.__getitem_param__", 1),
        ("mixed", 2),
        ("to_reader", 2),
        ("subscript_reader", 2),
        ("Row.__getitem_param__", 2),
        ("rec", 1),
        ("Countdown.down", 1),
        ("rec_reader", 2),
    ] {
        assert_eq!(instances(template), count, "instances of `{template}`");
    }
    let names: Vec<&str> = concrete
        .program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    for name in ["rec$mono", "Countdown.down$mono"] {
        assert!(names.contains(&name), "no concrete `{name}`: {names:?}");
    }
}

#[test]
fn post_elaboration_folds_parameter_arithmetic() {
    let shape = |compiler: Compiler| {
        let program = compiler
            .compile_source(
                "@no_inline\ndef f[n: Int]() -> Int:\n    var x = n * 2 + 1\n    if n > 3:\n        return x\n    return -x\n\ndef main():\n    print(f[5]())\n",
                std::path::Path::new("/tmp/mojito_post_elaboration.mojo"),
            )
            .expect("compile the generator");
        let concrete = program.concrete_mir().expect("elaborate");
        let (_, instance) = concrete
            .program
            .functions
            .iter()
            .find(|(name, _)| name == "f$mono$V5")
            .expect("the instance `f$mono$V5`");
        let instructions = mojito::mir::nested_instructions(&instance.body);
        (
            // Unfolded arithmetic: a scalar operator is `SIMD`'s dunder call,
            // the `call` of its method, until the pipeline inlines and folds
            // it.
            instructions.iter().any(|instruction| match instruction {
                mojito::mir::MirInstr::BinOp { .. } | mojito::mir::MirInstr::MethodCall { .. } => {
                    true
                }
                mojito::mir::MirInstr::Call { func, .. } => {
                    mojito::symbol::split_method_symbol(&func.0).is_some_and(|(_, method)| {
                        ["__mul__", "__add__", "__neg__", "__gt__"]
                            .iter()
                            .any(|dunder| method.starts_with(dunder))
                    })
                }
                _ => false,
            }),
            instructions
                .iter()
                .any(|instruction| matches!(instruction, mojito::mir::MirInstr::If { .. })),
        )
    };
    assert_eq!(
        shape(Compiler::default().with_pre_elaboration(true)),
        (false, false)
    );
    // With the pipeline off the mandatory inliner still inlines `SIMD`'s
    // always-inline dunders, and the guaranteed `canonicalize` after it
    // folds them and the static `if`, as the pin's `-O0` does (R2167).
    assert_eq!(
        shape(Compiler::default().with_pre_elaboration(false)),
        (false, false)
    );
}

#[test]
fn pointer_initializers_and_casts_run_without_the_pipeline() {
    // Without the pre-elaboration pipeline nothing inlines `Pointer`'s
    // declared casts and initializers before the elaborator, which binds
    // the cast's nominal
    // `Pointer[target_mut, T, o.unsafe_mut_cast[target_mut]()]` result
    // against the folded pointer; the mandatory inliner then splices each
    // instance's `out self` initializer.
    let output = |run: bool| {
        let compiler = Compiler::default().with_pre_elaboration(run);
        let program = compiler
            .compile_source(
                "def main():\n    var x = 3\n    var p = Pointer(to=x).unsafe_mut_cast[False]()\n    print(p[])\n",
                std::path::Path::new("/tmp/mojito_pointer_without_pipeline.mojo"),
            )
            .expect("compile the cast");
        compiler.execute(&program).expect("execute").output
    };
    assert_eq!(output(false), "3\n");
    assert_eq!(output(true), "3\n");
}

#[test]
fn compile_time_only_instances_leave_the_concrete_program() {
    let names = |compiler: Compiler| {
        let program = compiler
            .compile_source(
                "def main():\n    comptime for i in range(3):\n        print(i)\n",
                std::path::Path::new("/tmp/mojito_dead_symbols.mojo"),
            )
            .expect("compile the loop");
        let concrete = program.concrete_mir().expect("elaborate");
        concrete
            .program
            .functions
            .iter()
            .map(|(name, _)| name.clone())
            .collect::<Vec<_>>()
    };
    // Upstream runs `EliminateDeadSymbols` straight out of the elaborator
    // at every optimization level, so the switch keeps no such instance.
    for run in [false, true] {
        let pruned = names(Compiler::default().with_pre_elaboration(run));
        assert!(
            !pruned.iter().any(|name| name.contains("paramfor_")),
            "{pruned:?}"
        );
    }
}

#[test]
fn identical_instances_merge_into_one() {
    let names = |compiler: Compiler| {
        let program = compiler
            .compile_source(
                "@no_inline\ndef pick[n: Int]() -> Int:\n    comptime if n > 0:\n        return 1\n    else:\n        return 2\n\n\ndef main():\n    print(pick[1](), pick[2](), pick[-1]())\n",
                std::path::Path::new("/tmp/mojito_duplicate_functions.mojo"),
            )
            .expect("compile the picks");
        let concrete = program.concrete_mir().expect("elaborate");
        concrete
            .program
            .functions
            .iter()
            .map(|(name, _)| name.clone())
            .filter(|name| name.starts_with("pick"))
            .count()
    };
    // `EliminateDuplicateFunctions` runs at every optimization level.
    assert_eq!(names(Compiler::default().with_pre_elaboration(false)), 2);
    assert_eq!(names(Compiler::default().with_pre_elaboration(true)), 2);
}

#[test]
fn callers_of_merged_instances_merge_into_one() {
    let program = Compiler::default()
        .compile_source(
            "@no_inline\ndef foo[n: Int]() -> Int:\n    comptime if n > 0:\n        return 7\n    else:\n        return 7\n\n\n@no_inline\ndef bar[n: Int]() -> Int:\n    return foo[n]() + 10\n\n\ndef main():\n    print(bar[1](), bar[2]())\n",
            std::path::Path::new("/tmp/mojito_merged_callers.mojo"),
        )
        .expect("compile the callers");
    let concrete = program.concrete_mir().expect("elaborate");
    let count = |prefix: &str| {
        concrete
            .program
            .functions
            .iter()
            .filter(|(name, _)| name.starts_with(prefix))
            .count()
    };
    assert_eq!((count("foo"), count("bar")), (1, 1));
}

#[test]
fn self_forwarded_arguments_leave_the_instance_key() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/recursive_argument_instances.mojo");
    let program = Compiler::default()
        .compile_path(&path)
        .expect("compile the fixture");
    let concrete = program.concrete_mir().expect("elaborate");
    let instances = |template: &str| {
        concrete
            .counts
            .generators
            .iter()
            .find(|row| row.template == template)
            .map_or(0, |row| row.instances)
    };
    for (template, count) in [
        ("frec$REMOVED$ARG", 1),
        ("fkw$REMOVED$ARG", 1),
        ("fdeep$REMOVED$ARG", 1),
        ("Grid.mrec$REMOVED$ARG", 1),
        ("fother", 2),
        ("fboth", 2),
        ("Grid.ping", 2),
        ("Grid.pong", 2),
    ] {
        assert_eq!(instances(template), count, "instances of `{template}`");
    }
    let names: Vec<&str> = concrete
        .program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    for name in [
        "frec$REMOVED$ARG$mono",
        "fkw$REMOVED$ARG$mono",
        "fdeep$REMOVED$ARG$mono",
        "Grid.mrec$REMOVED$ARG$mono",
    ] {
        assert!(names.contains(&name), "no concrete `{name}`: {names:?}");
    }
}

#[test]
fn static_self_forwarded_struct_parameters_leave_the_instance_key() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/static_method_unread_owner_instances.mojo");
    let program = Compiler::default()
        .compile_path(&path)
        .expect("compile the fixture");
    let concrete = program.concrete_mir().expect("elaborate");
    let instances = |template: &str| {
        concrete
            .counts
            .generators
            .iter()
            .find(|row| row.template == template)
            .map_or(0, |row| row.instances)
    };
    for (template, count) in [
        ("S.st", 1),
        ("S.chained", 1),
        ("S.down", 1),
        ("S.down_self", 1),
        ("S.reads", 2),
        ("P.first", 2),
    ] {
        assert_eq!(instances(template), count, "instances of `{template}`");
    }
}

#[test]
fn compiler_reports_match_coverage_warnings_without_stderr() {
    let compiler = Compiler::default();
    let program = compiler
        .compile_unlinked(
            "def main():\n    var b = True\n    match b:\n        case True:\n            print(\"t\")\n    match 5:\n        case 0:\n            print(\"zero\")\n        case 0:\n            print(\"again\")\n        case _:\n            print(\"other\")\n",
        )
        .expect("a non-exhaustive match compiles");
    let messages: Vec<&str> = program
        .warnings()
        .iter()
        .map(|warning| warning.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "'match' is not exhaustive; missing case for 'False'",
            "case is unreachable; '0' is already covered by a previous case",
        ]
    );
    let execution = compiler.execute(&program).expect("execute");
    assert_eq!(execution.output, "t\nother\n");
}

/// A `try`'s `except` clauses no raise reaches warn at their `except`
/// keywords, in source order, as the pin warns `unreachable 'except'
/// clause`, and the program runs.
#[test]
fn compiler_reports_unreachable_except_clauses() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/ok/try_unreachable_except_warnings.mojo");
    let source = std::fs::read_to_string(&path).expect("read the fixture");
    let compiler = Compiler::default();
    let program = compiler.compile_path(&path).expect("the fixture compiles");
    let warnings: Vec<(usize, &str)> = program
        .warnings()
        .iter()
        .map(|warning| {
            let line = source[..warning.span.span.0].matches('\n').count() + 1;
            (line, warning.message.as_str())
        })
        .collect();
    assert_eq!(
        warnings,
        [
            (25, "unreachable 'except' clause"),
            (34, "unreachable 'except' clause"),
            (36, "unreachable 'except' clause"),
        ]
    );
    let execution = compiler.execute(&program).expect("execute");
    assert_eq!(execution.output, "rest\nnothing raises\n");
}

/// The coverage warnings of the enum, product, and conformer fixtures, in
/// the pin's order and wording: per statement in source order, a match's
/// unreachable cases in case order before its own missing-case warning.
#[test]
fn compiler_reports_enum_and_product_coverage_warnings_in_pin_order() {
    let warnings = |fixture: &str| {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(fixture);
        let source = std::fs::read_to_string(&path).expect("read the fixture");
        let program = Compiler::default()
            .compile_path(&path)
            .expect("the fixture compiles");
        program
            .warnings()
            .iter()
            .map(|warning| {
                let line = source[..warning.span.span.0].matches('\n').count() + 1;
                (line, warning.message.clone())
            })
            .collect::<Vec<_>>()
    };
    let unreachable = "case is unreachable; previous cases cover every value of the match subject";
    let covered = |value: &str| {
        format!("case is unreachable; '{value}' is already covered by a previous case")
    };
    let missing = |values: &str| format!("'match' is not exhaustive; missing {values}");
    assert_eq!(
        warnings("assets/ok/match_coverage_enums_and_products.mojo"),
        [
            (39, missing("case for 'some'")),
            (50, covered("some")),
            (64, unreachable.to_string()),
            (72, covered("some")),
            (69, missing("case for 'none'")),
            (77, missing("case for 'some, False'")),
            (87, missing("case for 'False, True'")),
            (
                105,
                missing("cases for 'False, False', 'False, True', and 'True, False'")
            ),
            (
                111,
                missing(
                    "cases for 'False, False, False, False', 'False, False, False, True', \
                     'False, False, True, False', 'False, False, True, True', \
                     'False, True, False, False', 'False, True, False, True', \
                     'False, True, True, False', 'False, True, True, True', and 7 more"
                )
            ),
            (
                119,
                "'match' is too complex to check for exhaustivity; add a '_' case".to_string()
            ),
            (144, covered("4")),
            (156, covered("0.5")),
            (168, covered("\"a\"")),
            (180, unreachable.to_string()),
            (188, covered("some")),
        ]
    );
    assert_eq!(
        warnings("assets/extensions/ok/match_coverage_enum_like_conformers.mojo"),
        [(69, missing("case for 'Leaf'")), (91, covered("A"))]
    );
}

#[test]
fn comptime_if_false_parameter_is_removed() {
    // The pipeline reads `f`'s `comptime if False` as a region, whose
    // untaken arm alone reads `n`, so `remove-unused-params` drops `n`.
    let source = "@no_inline\n\
                  def f[n: Int]() -> Int:\n\
                  \x20   comptime if False:\n\
                  \x20       comptime k = n * 2\n\
                  \x20       return k\n\
                  \x20   return 3\n\
                  \n\
                  def main():\n\
                  \x20   print(f[1](), f[2]())\n";
    let compiled = Compiler::default()
        .compile_source(source, std::path::Path::new("comptime_if_false.mojo"))
        .expect("compile");
    let mir = compiled.elaborated_mir();
    let (_, f) = mir
        .functions
        .iter()
        .find(|(name, _)| name == "f")
        .expect("`f`");
    assert_eq!(f.removed_params, [mojito::param_expr::ParamId::new("f", 0)]);
}

#[test]
fn keyword_collector_construction_is_named_by_the_call() {
    // The call builds its callee's `**kwargs` collector, the collector's
    // constructor and one `_insert` per keyword, as upstream's call does,
    // so an `@always_inline("nodebug")` callee inlines and no member table
    // records the constructor.
    let program = Compiler::default()
        .compile_source(
            "@always_inline(\"nodebug\")\ndef named(var **kwargs: Int) -> Int:\n    return len(kwargs)\n\ndef main():\n    print(named(a=1, b=2))\n",
            std::path::Path::new("/tmp/mojito_keyword_collector_construction.mojo"),
        )
        .expect("compile the keyword call");
    let concrete = program.concrete_mir().expect("elaborate");
    assert!(
        concrete
            .program
            .functions
            .iter()
            .all(|(name, _)| name != "named"),
        "the `**kwargs` callee stays a call"
    );
    for declaration in &concrete.program.declarations.structs {
        assert!(
            declaration.members_of("__init__").next().is_none(),
            "`{}` records a constructor in its member table",
            declaration.name
        );
    }
}

#[test]
fn callable_binder_function_value_inlines_through_canonicalize() {
    // An inlined `apply[double]` reads its binder as `double`'s function
    // constant, which `canonicalize` folds into a direct call, as KGEN's
    // `CallParamOp` canonicalizer does, so the next inliner round inlines a
    // `nodebug` `double` and a plain function stays a direct call.
    let compiled = Compiler::default()
        .compile_source(
            "@always_inline(\"nodebug\")\ndef apply[f: def(Int) thin -> Int](x: Int) -> Int:\n    return f(x)\n\n@always_inline(\"nodebug\")\ndef double(x: Int) -> Int:\n    return x * 2\n\n@no_inline\ndef plain(x: Int) -> Int:\n    return x + 1\n\ndef main():\n    print(apply[double](3))\n    print(apply[plain](3))\n",
            std::path::Path::new("/tmp/mojito_callable_binder_known_callee.mojo"),
        )
        .expect("compile the callable binder calls");
    let program = compiled.elaborated_mir();
    let (_, main) = program
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .expect("main");
    let instructions = mojito::mir::nested_instructions(&main.body);
    assert!(
        !instructions
            .iter()
            .any(|instruction| matches!(instruction, mojito::mir::MirInstr::CallIndirect { .. })),
        "a call through a known callee stays indirect"
    );
    assert!(
        instructions.iter().any(
            |instruction| matches!(instruction, mojito::mir::MirInstr::Call { func, .. } if func.0 == "plain")
        ),
        "`apply[plain]` does not call `plain` directly"
    );
    assert!(
        program.functions.iter().all(|(name, _)| name != "double"),
        "the `nodebug` `double` is not inlined"
    );
}

#[test]
fn automatic_inline_inlines_an_undecorated_capturing_nested_def() {
    // A nested `def` called directly is its capture storage's method, which
    // `automatic-inline` admits below its threshold as upstream's
    // `AutomaticInline` does; `@no_inline` keeps the call.
    let callees = |decoration: &str| {
        let source = format!(
            "def outer(x: Int) -> Int:\n    var y = x\n    {decoration}def get() {{imm y}} -> Int:\n        return y + 1\n    return get()\n\ndef counter() -> Int:\n    var c = 0\n    {decoration}def bump() {{mut c}}:\n        c += 3\n    bump()\n    bump()\n    return c\n\ndef main():\n    print(outer(4))\n    print(counter())\n"
        );
        let compiler = Compiler::default();
        let program = compiler
            .compile_source(
                &source,
                std::path::Path::new("/tmp/mojito_nested_def_inline.mojo"),
            )
            .expect("compile the nested defs");
        assert_eq!(compiler.execute(&program).expect("run").output, "5\n6\n");
        let concrete = program.concrete_mir().expect("elaborate");
        concrete
            .program
            .functions
            .iter()
            .filter(|(name, _)| !name.contains("$__storage."))
            .flat_map(|(_, function)| mojito::mir::nested_instructions(&function.body))
            .filter_map(|instruction| match instruction {
                mojito::mir::MirInstr::Call { func, .. } => Some(func.0.clone()),
                mojito::mir::MirInstr::MethodCall {
                    resolved: Some(target),
                    ..
                } => Some(target.clone()),
                _ => None,
            })
            .filter(|callee| callee.contains("$get") || callee.contains("$bump"))
            .collect::<Vec<_>>()
    };
    assert_eq!(callees(""), Vec::<String>::new());
    assert_eq!(callees("@no_inline\n    ").len(), 3);
}

#[test]
fn concrete_dead_symbols_removes_an_inlined_method_of_a_live_struct() {
    // `P` stays live through `show`'s parameter, but the `get` that
    // `automatic-inline` inlined into `main` is named by nothing, so the
    // concrete `eliminate-dead-symbols` removes it, as upstream's
    // `EliminateDeadSymbols` removes any symbol nothing references.
    let source = "@fieldwise_init\nstruct P(Copyable):\n    var x: Int\n\n    def get(self) -> Int:\n        return self.x + 1\n\n@no_inline\ndef show(p: P):\n    print(p.x)\n\ndef main():\n    var p = P(3)\n    print(p.get())\n    show(p)\n";
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            source,
            std::path::Path::new("/tmp/mojito_dead_inlined_method.mojo"),
        )
        .expect("compile the inlined method");
    assert_eq!(compiler.execute(&program).expect("run").output, "4\n3\n");
    let functions = &program.concrete_mir().expect("elaborate").program.functions;
    assert!(functions.iter().any(|(name, _)| name == "show"));
    let methods: Vec<_> = functions
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| name.starts_with("P."))
        .collect();
    assert_eq!(methods, Vec::<&str>::new());
}

#[test]
fn an_owned_argument_over_the_mem_to_reg_limit_stays_behind_its_address() {
    // Upstream's `LowerArgConventions` lowers an `owned_in_mem` argument to
    // a register only up to `mem-to-reg-size-limit` (256 bytes): `f`'s
    // 520-byte `Big` stays behind its pointer argument, whose field it
    // loads, and `main` passes a temporary of its own, while `g`'s 16-byte
    // `Small` is the value.
    let source = "@fieldwise_init\nstruct Big(TrivialRegisterPassable):\n    var v: SIMD[DType.float64, 64]\n    var n: Int\n\n@fieldwise_init\nstruct Small(TrivialRegisterPassable):\n    var a: Int\n    var n: Int\n\n@no_inline\ndef f(var b: Big) -> Int:\n    b.n += 1\n    return b.n\n\n@no_inline\ndef g(var s: Small) -> Int:\n    return s.n + 1\n\ndef main():\n    var b = Big(SIMD[DType.float64, 64](1.0), 41)\n    print(f(b), b.n)\n    print(g(Small(1, 2)))\n";
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            source,
            std::path::Path::new("/tmp/mojito_owned_in_memory.mojo"),
        )
        .expect("compile the owned-in-memory probe");
    assert_eq!(
        compiler.execute(&program).expect("run").output,
        "42 41\n3\n"
    );
    let functions = &program.concrete_mir().expect("elaborate").program.functions;
    let function = |name: &str| {
        &functions
            .iter()
            .find(|(found, _)| found == name)
            .unwrap_or_else(|| panic!("concrete {name}"))
            .1
    };
    let entry_ty = |name: &str| {
        let function = function(name);
        function.reg_types[&function.entry_regs[0].0].clone()
    };
    assert!(
        matches!(
            entry_ty("f").kind(),
            mojito::types::TyKind::KgenPointer { .. }
        ),
        "{}",
        entry_ty("f")
    );
    assert!(
        !matches!(
            entry_ty("g").kind(),
            mojito::types::TyKind::KgenPointer { .. }
        ),
        "{}",
        entry_ty("g")
    );
    let f = function("f");
    assert!(
        !f.body.instrs.iter().any(|instruction| matches!(
            &**instruction,
            mojito::mir::MirInstr::StackAllocation { .. }
        )),
        "f stores its argument"
    );
    let main = function("main");
    let operand = main
        .body
        .instrs
        .iter()
        .find_map(|instruction| match &**instruction {
            mojito::mir::MirInstr::Call { func, args, .. } if func.0 == "f" => Some(args[0]),
            _ => None,
        })
        .expect("main calls f");
    assert!(
        matches!(
            main.reg_types[&operand.0].kind(),
            mojito::types::TyKind::Ref(_)
        ),
        "{}",
        main.reg_types[&operand.0]
    );
}

#[test]
fn an_owned_memory_only_argument_stays_behind_its_address() {
    // Upstream's caller passes a `var` argument `owned_in_mem`, which
    // `LowerArgConventions` lowers to a register only for a
    // register-passable type: `g`'s memory-only `Pt` and `count`'s owned
    // keyword collector stay behind their pointer arguments, `g` loads
    // `p.x` through its own, and `main` passes a temporary of its own.
    let source = "@fieldwise_init\nstruct Pt(Copyable, Movable):\n    var x: Int\n    var y: Int\n\n@no_inline\ndef g(var p: Pt) -> Int:\n    return p.x + 1\n\n@no_inline\ndef count(var **kwargs: Int) -> Int:\n    return len(kwargs)\n\ndef main():\n    var p = Pt(1, 2)\n    print(g(p.copy()), p.y)\n    print(count(a=1, b=2))\n";
    let compiler = Compiler::default();
    let program = compiler
        .compile_source(
            source,
            std::path::Path::new("/tmp/mojito_owned_memory_only.mojo"),
        )
        .expect("compile the owned memory-only probe");
    assert_eq!(compiler.execute(&program).expect("run").output, "2 2\n2\n");
    let functions = &program.concrete_mir().expect("elaborate").program.functions;
    let function = |name: &str| {
        &functions
            .iter()
            .find(|(found, _)| found == name)
            .unwrap_or_else(|| panic!("concrete {name}"))
            .1
    };
    for name in ["g", "count"] {
        let callee = function(name);
        let entry = &callee.reg_types[&callee.entry_regs[0].0];
        assert!(
            matches!(entry.kind(), mojito::types::TyKind::KgenPointer { .. }),
            "{name}: {entry}"
        );
    }
    let g = function("g");
    let argument = g.entry_regs[0];
    assert!(
        !g.body.instrs.iter().any(|instruction| matches!(
            &**instruction,
            mojito::mir::MirInstr::StackAllocation { .. }
        ) || matches!(
            &**instruction,
            mojito::mir::MirInstr::GetField { base, .. } if *base == argument
        )),
        "g stores its argument or reads its whole value"
    );
    let main = function("main");
    for callee in ["g", "count"] {
        let operand = main
            .body
            .instrs
            .iter()
            .find_map(|instruction| match &**instruction {
                mojito::mir::MirInstr::Call { func, args, .. } if func.0 == callee => Some(args[0]),
                _ => None,
            })
            .unwrap_or_else(|| panic!("main calls {callee}"));
        assert!(
            matches!(
                main.reg_types[&operand.0].kind(),
                mojito::types::TyKind::Ref(_)
            ),
            "{callee}: {}",
            main.reg_types[&operand.0]
        );
    }
}

#[test]
fn automatic_inline_prices_a_call_location_as_the_pin() {
    // Upstream's `kgen.source_loc` gives `(line, column, file)` as three
    // results, and the pin's count leaves the op out beyond the
    // `pop.cast_from_builtin` each `Int` field takes: an undecorated `g` of
    // `n` `s += x` statements over `var s = 1` reports `main`'s call while
    // the pin inlines it, up to n = 43 returning `call_location().line()`
    // and up to n = 41 returning `loc.line() + loc.column()`.
    let printed = |tail: &str, n: usize| {
        let body = "    s += x\n".repeat(n);
        let source = format!(
            "from std.reflection import call_location\n\n@no_inline\ndef sink(a: Int):\n    print(a)\n\ndef g(x: Int) -> Int:\n    var s = 1\n{body}    sink(s)\n{tail}\n\n\n\ndef main():\n    print(g(1))\n"
        );
        let compiler = Compiler::default();
        let program = compiler
            .compile_source(
                &source,
                std::path::Path::new("/tmp/mojito_call_location_cost.mojo"),
            )
            .expect("compile the call_location probe");
        let output = compiler.execute(&program).expect("run").output;
        output.lines().last().expect("g's result").to_string()
    };
    let line = "    return call_location().line()";
    // `g` returns from line n + 10; `main` calls it from line n + 15.
    assert_eq!(printed(line, 43), "58");
    assert_eq!(printed(line, 44), "54");
    let sum = "    var loc = call_location()\n    return loc.line() + loc.column()";
    // `call_location()`'s `(` sits at n + 10:28; `main`'s call at n + 16:12.
    assert_eq!(printed(sum, 41), "69");
    assert_eq!(printed(sum, 42), "80");
}

#[test]
fn a_reference_reached_through_a_bare_ref_parameter_carries_its_binder() {
    // Upstream's bare `ref` parameter declares an infer-only `x_is_mut` and
    // an origin over it; a reference reached through it is `mut=x_is_mut`,
    // which a call binds, not `immutable`. A read receiver's reference
    // stays `immutable`.
    use mojito::origin::Mutability;
    let src = "struct T:\n    var entries: List[Int]\n\n    def __init__(out self):\n        self.entries = [1, 2]\n\n    \
               def at(ref self, i: Int) -> ref[self.entries[0]] Int:\n        return self.entries[i]\n\n    \
               def peek(self, i: Int) -> ref[self.entries[0]] Int:\n        return self.entries[i]\n\n\
               def pick(ref x: Int) -> ref[x] Int:\n    return x\n\n\
               def through(k: Int, ref x: Int) -> ref[x] Int:\n    return pick(x)\n\n\
               def main():\n    var t = T()\n    t.at(0) = 5\n    var y = 1\n    through(0, y) += 3\n    print(t.peek(0), y)\n";
    let compiled = Compiler::default()
        .compile_source(src, std::path::Path::new("compiler_test.mojo"))
        .expect("compile");
    let mir = compiled.mir();
    assert!(
        mir.invariant_errors.is_empty(),
        "{:?}",
        mir.invariant_errors
    );
    let returned = |name: &str| {
        let function = &mir
            .functions
            .iter()
            .find(|(lowered, _)| lowered == name)
            .unwrap_or_else(|| panic!("{name} MIR"))
            .1;
        let Some(mojito::mir::MirTerm::Return(Some(register))) = Some(&function.body.term) else {
            panic!("{name} returns a register: {function:#?}");
        };
        match function.reg_types.get(&register.0).map(Ty::kind) {
            Some(mojito::types::TyKind::Ref(reference)) => reference.mutability.clone(),
            other => panic!("{name} returns a reference, not {other:?}"),
        }
    };
    assert_eq!(returned("T.at"), binder_mutability("T.at", "$self_is_mut"));
    assert_eq!(returned("T.peek"), Mutability::Immutable);
    assert_eq!(
        returned("through"),
        binder_mutability("through", "$x_is_mut")
    );
}

#[test]
fn a_reference_reached_through_a_declared_ref_clause_carries_its_origin_binder() {
    // A `ref[o]` handle over `o: Origin[mut=m]` is as mutable as `o`, as the
    // checked body types it, not the binder a bare `ref` infers.
    let src = "struct T:\n    var entries: List[Int]\n\n    def __init__(out self):\n        self.entries = [1, 2]\n\n    \
               def at[m: Bool, //, o: Origin[mut=m]](ref[o] self, i: Int) -> ref[self.entries[0]] Int:\n        return self.entries[i]\n\n\
               def pick(ref x: Int) -> ref[x] Int:\n    return x\n\n\
               def through[m: Bool, //, o: Origin[mut=m]](k: Int, ref[o] x: Int) -> ref[o] Int:\n    return pick(x)\n\n\
               def main():\n    var t = T()\n    t.at(0) = 5\n    var y = 1\n    through(0, y) += 3\n    print(t.entries[0], y)\n";
    let compiler = Compiler::default();
    let compiled = compiler
        .compile_source(src, std::path::Path::new("compiler_test.mojo"))
        .expect("compile");
    assert_eq!(compiler.execute(&compiled).expect("run").output, "5 4\n");
    let mir = compiled.mir();
    let returned = |name: &str| {
        let function = &mir
            .functions
            .iter()
            .find(|(lowered, _)| lowered == name)
            .unwrap_or_else(|| panic!("{name} MIR"))
            .1;
        let mojito::mir::MirTerm::Return(Some(register)) = &function.body.term else {
            panic!("{name} returns a register: {function:#?}");
        };
        match function.reg_types.get(&register.0).map(Ty::kind) {
            Some(mojito::types::TyKind::Ref(reference)) => reference.mutability.clone(),
            other => panic!("{name} returns a reference, not {other:?}"),
        }
    };
    assert_eq!(returned("T.at"), binder_mutability("T.at", "m"));
    assert_eq!(returned("through"), binder_mutability("through", "m"));
}

/// The symbolic mutability of the `Bool` binder at slot 0 of `owner`, the
/// `mut=` binder its first origin binder declares.
fn binder_mutability(owner: &str, name: &str) -> mojito::origin::Mutability {
    mojito::origin::Mutability::param(mojito::param_expr::ParamRef {
        id: mojito::param_expr::ParamId::new(owner, 0),
        name: name.into(),
    })
}
