use mojito::dialect::kgen::param::lane::CtLane;
use mojito::dialect::kgen::param::value::{PayloadLane, PayloadValue, PayloadValueField};
use mojito::dialect::registered_context;
use mojito::dialect::types::PayloadDtype;
use mojito::{Binding, Compiler, CompilerError, RuntimeError, TypeError, check_program, parse};
use std::path::Path;

/// Compile a snippet program through the whole-program `Compiler`, which
/// permits executable module-scope statements, and execute it on the VM
/// backend (the sole executor).
fn execute(source: &str) -> Result<mojito::Execution, CompilerError> {
    let compiler = Compiler::default().with_snippet_module_scope();
    let program = compiler
        .compile_source(source, Path::new("evaluator_test.mojo"))
        .expect("compile error");
    compiler.execute(&program)
}

/// Run a program, returning its global (top-level) bindings for value
/// inspection. These tests exercise evaluation semantics; static errors are
/// `checker_test`'s job.
fn run(source: &str) -> Vec<Binding> {
    execute(source).expect("runtime error").bindings
}

/// [`run`], under its historical name for the tests that construct public
/// variadic Tuples.
fn run_compiled(source: &str) -> Vec<Binding> {
    run(source)
}

/// Run a program that is expected to fail at runtime, returning the error.
fn run_err(source: &str) -> RuntimeError {
    match execute(source) {
        Err(CompilerError::Runtime(error)) => error,
        Err(other) => panic!("expected a runtime error, got: {other}"),
        Ok(_) => panic!("expected a runtime error"),
    }
}

/// Run a program and return its captured `print` output.
fn output(source: &str) -> String {
    execute(source).expect("runtime error").output
}

#[test]
fn bounded_trait_dispatch_preserves_raising_effects_at_runtime() {
    assert_eq!(
        output(
            "trait Fallible:\n    def run(self) raises -> Int: ...\n\n@fieldwise_init\nstruct Failure(Fallible):\n    var code: Int\n    def run(self) raises -> Int:\n        raise \"failed\"\n        return self.code\n\ndef invoke[T: Fallible](value: T) raises -> Int:\n    return value.run()\n\ndef main():\n    try:\n        var ignored = invoke(Failure(7))\n    except error:\n        print(\"caught trait effect\")\n"
        ),
        "caught trait effect\n"
    );
}

#[test]
fn nested_block_reassigns_an_outer_var() {
    // `var` is block-scoped, so a value used after a branch is declared before it
    // and reassigned inside; a bare assignment to the outer `var` needs no `var`.
    assert_eq!(
        output(
            "def main():\n    var value = 0\n    if True:\n        value = 7\n    print(value)\n"
        ),
        "7\n"
    );
}

fn find<'b>(bindings: &'b [Binding], name: &str) -> &'b Binding {
    bindings
        .iter()
        .find(|binding| binding.name == name)
        .unwrap_or_else(|| panic!("no binding named '{name}'"))
}

fn binding(bindings: &[Binding], name: &str) -> PayloadValue {
    find(bindings, name).value.clone()
}

/// A binding's text as `print` shows it: a frozen `SIMD`'s lanes without
/// their type, one lane bare.
fn shown(bindings: &[Binding], name: &str) -> String {
    let text = find(bindings, name).text.as_str();
    let lanes = text.split_once(" : SIMD[").map_or(text, |(lanes, _)| lanes);
    match lanes
        .strip_prefix('[')
        .and_then(|lanes| lanes.strip_suffix(']'))
    {
        Some(lane) if !lane.contains(", ") => lane.to_string(),
        _ => lanes.to_string(),
    }
}

/// A `Bool` binding, frozen as the scalar its one bit holds.
const fn boolean(value: bool) -> PayloadValue {
    PayloadValue::Bool(value)
}

/// A `Float64` binding, frozen as its bits.
const fn float(value: f64) -> PayloadValue {
    PayloadValue::Float(value.to_bits())
}

/// Assert `value` is a frozen instance of the struct `expected`: a
/// `String` freezes as its text, and a nominal `Tuple` as its elements.
fn assert_nominal(value: &PayloadValue, expected: &str) {
    match value {
        PayloadValue::Str(_) if expected == "String" => {}
        PayloadValue::Tuple(_) if expected == "Tuple" => {}
        PayloadValue::Struct { name, .. }
            if name.as_str() == expected
                || name.ends_with(&format!("${expected}"))
                || name.starts_with(&format!("{expected}$"))
                || name.contains(&format!("${expected}$")) => {}
        other => panic!("expected nominal {expected}, got {other:?}"),
    }
}

#[test]
fn evaluates_operator_precedence() {
    let e = run("var a: Int = 1 + 2 * 3\nvar b: Int = (1 + 2) * 3\n");
    assert_eq!(binding(&e, "a"), PayloadValue::Int(7));
    assert_eq!(binding(&e, "b"), PayloadValue::Int(9));
}

#[test]
fn evaluates_unary_and_boolean_logic() {
    let e = run("var x: Int = -5\nvar y: Bool = not False\nvar z: Bool = 1 < 2 and 2 <= 2\n");
    assert_eq!(binding(&e, "x"), PayloadValue::Int(-5));
    assert_eq!(binding(&e, "y"), boolean(true));
    assert_eq!(binding(&e, "z"), boolean(true));
}

#[test]
fn string_concatenation_and_equality() {
    // Literal `+` stays on StringLiteral; the annotated binding materializes
    // the nominal String through the @implicit literal constructor, and the
    // mixed comparison dispatches the struct's `__eq__`.
    let e = run(
        "var s: String = \"foo\" + \"bar\"\nvar eq: Bool = s == \"foobar\"\nvar lit: String = \"foo\" + \"bar\"\n",
    );
    assert_eq!(binding(&e, "s"), PayloadValue::Str("foobar".to_string()));
    assert_eq!(binding(&e, "eq"), boolean(true));
    assert_eq!(binding(&e, "lit"), PayloadValue::Str("foobar".to_string()));
    assert_eq!(
        output("var lit: String = \"foo\" + \"bar\"\nprint(lit)\n"),
        "foobar\n"
    );
}

#[test]
fn and_or_short_circuit() {
    // Division by zero would fail at runtime if either right-hand side ran.
    let e = run("var a: Bool = False and (1 // 0 == 0)\nvar b: Bool = True or (1 // 0 == 0)\n");
    assert_eq!(binding(&e, "a"), boolean(false));
    assert_eq!(binding(&e, "b"), boolean(true));
}

#[test]
fn functions_and_nested_calls() {
    let e = run(
        "def add(x: Int, y: Int) -> Int:\n    return x + y\n\ndef square(n: Int) -> Int:\n    return n * n\n\nvar r: Int = square(add(1, 2))\n",
    );
    assert_eq!(binding(&e, "r"), PayloadValue::Int(9));
}

#[test]
fn named_out_result_is_returned_without_a_caller_argument() {
    assert_eq!(
        output(
            "def doubled(value: Int, out result: Int):\n    result = value * 2\n\ndef main():\n    print(doubled(21))\n"
        ),
        "42\n"
    );
}

#[test]
fn callable_parameter_invokes_a_function_value() {
    let actual = output(
        "def increment(x: Int) -> Int:\n    return x + 1\n\ndef apply(cb: def(Int) thin -> Int, x: Int) -> Int:\n    return (cb)(x)\n\ndef main():\n    var callback: def(Int) thin -> Int = increment\n    print(apply(callback, 41))\n",
    );
    assert_eq!(actual, "42\n");
}

#[test]
fn generic_function_value_rejects_contextual_specialization() {
    // Current Mojo does not infer a generic specialization from a local
    // callable annotation: the unbound generator does not convert to it.
    let program = parse(
        "def identity[T: Copyable & Movable](value: T) -> T:\n    return value.copy()\n\ndef main():\n    var callback: def(Int) thin -> Int = identity\n    print(callback(42))\n",
    )
    .expect("parse");
    assert!(matches!(
        check_program(&registered_context(), &program),
        Err(TypeError::GeneratorConversion { .. })
    ));
}

#[test]
fn overloaded_function_value_uses_its_contextual_signature() {
    assert_eq!(
        output(
            "def choose(value: Int) -> Int:\n    return value + 1\n\ndef choose(value: StringLiteral) -> Int:\n    return String(value).byte_length()\n\ndef main():\n    var callback: def(Int) thin -> Int = choose\n    print(callback(41))\n"
        ),
        "42\n"
    );
}

#[test]
fn raising_callable_value_is_caught() {
    let actual = output(
        "def boom() raises -> Int:\n    raise \"boom\"\n    return 0\n\ndef invoke(callback: def() raises thin -> Int) raises -> Int:\n    return callback()\n\ndef main():\n    try:\n        var ignored = invoke(boom)\n    except error:\n        print(\"caught callable\")\n",
    );
    assert_eq!(actual, "caught callable\n");
}

#[test]
fn inner_scope_shadows_outer() {
    let e = run(
        "var x: Int = 1\ndef f() -> Int:\n    var x: Int = 99\n    return x\n\nvar outer: Int = x\nvar inner: Int = f()\n",
    );
    assert_eq!(binding(&e, "outer"), PayloadValue::Int(1));
    assert_eq!(binding(&e, "inner"), PayloadValue::Int(99));
}

#[test]
fn local_reference_reads_and_writes_owner_storage() {
    assert_eq!(
        output(
            "def main():\n    var value: Int = 1\n    ref alias = value\n    alias = 4\n    print(value)\n"
        ),
        "4\n"
    );
}

#[test]
fn local_reference_index_is_evaluated_once() {
    assert_eq!(
        output(
            "@fieldwise_init\nstruct Cursor:\n    var count: Int\n    def next(mut self) -> Int:\n        var old = self.count\n        self.count += 1\n        return old\n\ndef main():\n    var values: List[Int] = [10, 20]\n    var cursor = Cursor(0)\n    ref alias = values[cursor.next()]\n    print(alias)\n    print(alias)\n    print(cursor.count)\n"
        ),
        "10\n10\n1\n"
    );
}

#[test]
fn mut_self_mutation_persists() {
    assert_eq!(
        output(
            "@fieldwise_init\nstruct Counter:\n    var value: Int\n    def bump(mut self):\n        self.value += 1\n\ndef main():\n    var counter = Counter(1)\n    counter.bump()\n    print(counter.value)\n"
        ),
        "2\n"
    );
}

#[test]
fn parametric_mutability_ref_parameter_executes() {
    assert_eq!(
        output(
            "def set[origin: Origin[mut=True]](ref[origin] value: Int):\n    value = 9\n\ndef main():\n    var value = 1\n    set(value)\n    print(value)\n"
        ),
        "9\n"
    );
}

#[test]
fn returned_reference_aliases_caller_storage() {
    assert_eq!(
        output(
            "def borrow[origin: Origin[mut=True]](ref[origin] value: Int) -> ref[origin] Int:\n    return value\n\ndef main():\n    var value = 1\n    ref alias = borrow(value)\n    alias = 7\n    print(alias)\n    print(value)\n"
        ),
        "7\n7\n"
    );
}

#[test]
fn returned_reference_preserves_receiver_projection() {
    assert_eq!(
        output(
            "@fieldwise_init\nstruct Box:\n    var value: Int\n    def get(ref self) -> ref[origin_of(self.value)] Int:\n        return self.value\n\ndef main():\n    var box = Box(2)\n    ref alias = box.get()\n    alias = 8\n    print(box.value)\n"
        ),
        "8\n"
    );
}

#[test]
fn union_reference_return_keeps_dynamic_identity() {
    assert_eq!(
        output(
            "def choose(ref left: Int, ref right: Int, first: Bool) -> ref[left, right] Int:\n    if first:\n        return left\n    return right\n\ndef main():\n    var left = 1\n    var right = 2\n    ref alias = choose(left, right, False)\n    alias = 9\n    print(left, right)\n"
        ),
        "1 9\n"
    );
}

#[test]
fn returned_index_reference_captures_the_selected_element() {
    assert_eq!(
        output(
            "def element(ref values: List[Int], index: Int) -> ref[origin_of(values[index])] Int:\n    return values[index]\n\ndef main():\n    var values: List[Int] = [3, 4]\n    ref alias = element(values, 1)\n    alias = 12\n    print(values[1])\n"
        ),
        "12\n"
    );
}

#[test]
fn closure_captures_enclosing_local_downward() {
    let e = run(
        "def adder(n: Int) -> Int:\n    def add_n(x: Int) {n} -> Int:\n        return x + n\n    return add_n(100)\n\nvar c: Int = adder(42)\n",
    );
    assert_eq!(binding(&e, "c"), PayloadValue::Int(142));
}

#[test]
fn closure_value_carries_its_mutable_environment_through_a_callable_binder() {
    // The closure's storage passes through an `F: def(...)` binder; a
    // run-time `def(...)` parameter rejects it (see `checker_test`).
    assert_eq!(
        output(
            "def apply_twice[F: def(Int) -> None](callback: F):\n    callback(2)\n    callback(3)\n\ndef total() -> Int:\n    var sum: Int = 0\n    def add(value: Int) {mut sum}:\n        sum += value\n    apply_twice(add)\n    return sum\n\ndef main():\n    print(total())\n"
        ),
        "5\n"
    );
}

// Note: closure-escape (`return helper` / `f = g`), undefined-variable, and
// argument type-mismatch are now caught statically by the checker (see
// `checker_test`), not at VM runtime, so those cases moved there.

#[test]
fn arity_mismatch_is_an_error() {
    let program =
        parse("def f(x: Int) -> Int:\n    return x\n\nvar a: Int = f(1, 2)\n").expect("parse");
    assert!(matches!(
        check_program(&registered_context(), &program),
        Err(TypeError::ArityMismatch { .. })
    ));
}

#[test]
fn type_mismatch_in_arithmetic_is_an_error() {
    let program = parse("var a: Int = 1 + True\n").expect("parse");
    assert!(matches!(
        check_program(&registered_context(), &program),
        Err(TypeError::BadOperator { .. })
    ));
}

// --- Structs ---

const POINT: &str = "@fieldwise_init\nstruct Point:\n    var x: Int\n    var y: Int\n\n    def sum(self) -> Int:\n        return self.x + self.y\n\n    def scaled(self, k: Int) -> Int:\n        return self.sum() * k\n\n";

#[test]
fn constructs_and_reads_fields() {
    let e = run(&format!(
        "{POINT}var p: Point = Point(3, 4)\nvar a: Int = p.x\nvar b: Int = p.y\n"
    ));
    assert_eq!(binding(&e, "a"), PayloadValue::Int(3));
    assert_eq!(binding(&e, "b"), PayloadValue::Int(4));
}

#[test]
fn handwritten_constructor_shares_default_and_keyword_call_binding() {
    assert_eq!(
        output(
            "struct Box:\n    var value: Int\n    def __init__(out self, value: Int = 3):\n        self.value = value\n\ndef main():\n    var a = Box()\n    var b = Box(value=7)\n    print(a.value, b.value)\n"
        ),
        "3 7\n"
    );
}

#[test]
fn trait_default_method_is_materialized_and_can_be_overridden() {
    let actual = output(
        "trait Named:\n    def name(self) -> String: ...\n    def describe(self) -> String:\n        return self.name() + \"!\"\n\n@fieldwise_init\nstruct Defaulted(Named):\n    var label: String\n    def name(self) -> String:\n        return self.label\n\n@fieldwise_init\nstruct Overridden(Named):\n    var label: String\n    def name(self) -> String:\n        return self.label\n    def describe(self) -> String:\n        return \"override \" + self.label\n\ndef main():\n    var a = Defaulted(\"default\")\n    var b = Overridden(\"custom\")\n    print(a.describe())\n    print(b.describe())\n",
    );
    assert_eq!(actual, "default!\noverride custom\n");
}

#[test]
fn opaque_trait_bound_dispatches_indexing() {
    let actual = output(
        "trait IntIndexer:\n    def __getitem__(self, index: Int) -> Int: ...\n\n@fieldwise_init\nstruct Pair(IntIndexer):\n    var first: Int\n    var second: Int\n    def __getitem__(self, index: Int) -> Int:\n        if index == 0:\n            return self.first\n        return self.second\n\ndef second[T: IntIndexer](value: T) -> Int:\n    return value[1]\n\ndef main():\n    print(second(Pair(3, 7)))\n",
    );
    assert_eq!(actual, "7\n");
}

#[test]
fn indexer_values_normalize_once_for_nominal_collection_reads_and_writes() {
    let actual = output(
        "@fieldwise_init\nstruct Offset(Indexer):\n    var value: Int\n    def __mlir_index__(self) -> __mlir_type.index:\n        print(\"normalize\", self.value)\n        return self.value.__mlir_index__()\n\ndef main():\n    var values: List[Int] = [3, 7, 11]\n    values[Offset(1)] = 9\n    print(values[Offset(1)])\n",
    );
    assert_eq!(actual, "normalize 1\nnormalize 1\n9\n");
}

#[test]
fn a_user_indexer_overload_receives_the_source_value_without_normalization() {
    let actual = output(
        "@fieldwise_init\nstruct Offset(Indexer):\n    var value: Int\n    def __mlir_index__(self) -> __mlir_type.index:\n        print(\"unexpected normalization\")\n        return self.value.__mlir_index__()\n\n@fieldwise_init\nstruct Bag:\n    var value: Int\n    def __getitem__(self, offset: Offset) -> Int:\n        return self.value + offset.value\n\ndef main():\n    print(Bag(3)[Offset(4)])\n",
    );
    assert_eq!(actual, "7\n");
}

#[test]
fn a_user_setitem_index_type_receives_the_source_value_without_normalization() {
    let actual = output(
        "@fieldwise_init\nstruct Offset(Indexer):\n    var value: Int\n    def __mlir_index__(self) -> __mlir_type.index:\n        print(\"unexpected normalization\")\n        return self.value.__mlir_index__()\n\n@fieldwise_init\nstruct Bag:\n    var value: Int\n    def __getitem__(self, offset: Offset) -> Int:\n        return self.value\n    def __setitem__(mut self, offset: Offset, value: Int):\n        self.value = value + offset.value\n\ndef main():\n    var bag = Bag(0)\n    bag[Offset(3)] = 7\n    print(bag.value)\n",
    );
    assert_eq!(actual, "10\n");
}

#[test]
fn writable_value_formats_through_its_string_hook() {
    let actual = output(
        "@fieldwise_init\nstruct Temperature(Writable):\n    var degrees: Int\n    def write_to(self, mut writer: Some[Writer]):\n        writer.write(self.degrees, \" degrees\")\n\ndef main():\n    print(Temperature(21))\n",
    );
    assert_eq!(actual, "21 degrees\n");
}

#[test]
fn writable_default_reflects_fields() {
    let actual = output(
        "@fieldwise_init\nstruct Point(Writable):\n    var x: Int\n    var y: Int\n\ndef main():\n    print(Point(2, 5))\n",
    );
    assert_eq!(actual, "Point(x=2, y=5)\n");
}

#[test]
fn writable_repr_and_string_format_use_writer_rendering() {
    let actual = output(
        "@fieldwise_init\nstruct Point(Writable):\n    var x: Int\n    def write_to(self, mut writer: Some[Writer]):\n        writer.write(\"point=\", self.x)\n    def write_repr_to(self, mut writer: Some[Writer]):\n        writer.write(\"Point[\", self.x, \"]\")\n\ndef main():\n    var point = Point(4)\n    print(String(point))\n    print(repr(point))\n    print(\"{} / {!r} / {}\".format(point, point, point))\n",
    );
    assert_eq!(actual, "point=4\nPoint[4]\npoint=4 / Point[4] / point=4\n");
}

#[test]
fn keyword_only_mut_parameter_after_a_pack_collector_writes_back() {
    // The collector occupies a frame slot of its own, so the keyword-only
    // `mut` parameter after it still binds the caller's place.
    let actual = output(
        "@fieldwise_init\nstruct E(ImplicitlyCopyable):\n    var k: Int\n    def fe[*Ts: Writable](self, mut w: String, *args: *Ts, mut auto_idx: Int):\n        comptime for i in range(Ts.length):\n            if i == auto_idx:\n                args[i].write_to(w)\n        auto_idx += 1\n\ndef fe2[*Ts: Writable](mut w: String, *args: *Ts, mut auto_idx: Int):\n    comptime for i in range(Ts.length):\n        if i == auto_idx:\n            args[i].write_to(w)\n    auto_idx += 1\n\ndef go[*Ts: Writable](*args: *Ts) -> String:\n    var b = String()\n    var a = 0\n    fe2(b, *args, auto_idx=a)\n    return b^\n\ndef main():\n    var b = String()\n    var a = 0\n    var e = E(1)\n    e.fe(b, 1, \"x\", auto_idx=a)\n    e.fe(b, 1, \"x\", auto_idx=a)\n    fe2(b, 1, \"x\", auto_idx=a)\n    print(b, a)\n    print(go(2, \"x\"))\n",
    );
    assert_eq!(actual, "1x 3\n2\n");
}

#[test]
fn hashable_contributes_to_a_caller_provided_hasher() {
    let actual = output(
        "from std.hash import Hasher\n\n@fieldwise_init\nstruct Pair(Hashable):\n    var left: Int\n    var right: Int\n    def __hash__(self, mut hasher: Some[Hasher]):\n        hasher.update(self.left)\n        hasher.update(self.right)\n\ndef main():\n    print(hash(Pair(1, 2)) == hash(Pair(1, 2)))\n    print(hash(Pair(1, 2)) == hash(Pair(2, 1)))\n",
    );
    assert_eq!(actual, "True\nFalse\n");
}

#[test]
fn buffer_writer_receives_multiple_writable_values() {
    let actual = output(
        "@fieldwise_init\nstruct BufferWriter(Writer):\n    var buffer: String\n    def write_string(mut self, value: StringSlice):\n        self.buffer = self.buffer + String(value)\n\ndef main():\n    var writer = BufferWriter(\"\")\n    writer.write(\"count=\", 3, \" ok=\", True)\n    print(writer.buffer)\n",
    );
    assert_eq!(actual, "count=3 ok=True\n");
}

#[test]
fn method_reads_self_and_calls_sibling_method() {
    let e = run(&format!(
        "{POINT}var p: Point = Point(3, 4)\nvar s: Int = p.sum()\nvar sc: Int = p.scaled(10)\n"
    ));
    assert_eq!(binding(&e, "s"), PayloadValue::Int(7));
    assert_eq!(binding(&e, "sc"), PayloadValue::Int(70)); // (3+4) * 10
}

#[test]
fn nested_struct_fields_and_chained_access() {
    let e = run(
        "@fieldwise_init\nstruct Inner:\n    var v: Int\n\n@fieldwise_init\nstruct Outer:\n    var inner: Inner\n    var tag: Int\n\nvar o: Outer = Outer(Inner(5), 9)\nvar v: Int = o.inner.v\nvar t: Int = o.tag\n",
    );
    assert_eq!(binding(&e, "v"), PayloadValue::Int(5));
    assert_eq!(binding(&e, "t"), PayloadValue::Int(9));
}

#[test]
fn struct_passed_to_a_function_is_copied() {
    // The function receives the struct by value and reads a field.
    let e = run(&format!(
        "{POINT}def first(q: Point) -> Int:\n    return q.x\n\nvar p: Point = Point(8, 9)\nvar r: Int = first(p)\n"
    ));
    assert_eq!(binding(&e, "r"), PayloadValue::Int(8));
}

// --- Numbers: Float64, UInt, conversions ---

#[test]
fn floor_division_and_modulo_floor_toward_negative_infinity() {
    let e = run(
        "var a: Int = -7 // 2\nvar b: Int = -7 % 2\nvar c: Int = 7 // -2\nvar d: Int = 7 % -2\n",
    );
    assert_eq!(binding(&e, "a"), PayloadValue::Int(-4)); // floor(-3.5)
    assert_eq!(binding(&e, "b"), PayloadValue::Int(1)); // remainder takes the divisor's sign
    assert_eq!(binding(&e, "c"), PayloadValue::Int(-4));
    assert_eq!(binding(&e, "d"), PayloadValue::Int(-1));
}

#[test]
fn power_and_true_division() {
    let e = run("var p: Int = 2 ** 10\nvar h: Float64 = 7 / 2\nvar r: Float64 = 2.0 ** 0.5\n");
    assert_eq!(binding(&e, "p"), PayloadValue::Int(1024));
    assert_eq!(binding(&e, "h"), float(3.5)); // true division of ints -> Float64
    // `Float64.__pow__` runs the pin's body, whose digits are the pin's.
    assert_eq!(binding(&e, "r"), float(std::f64::consts::SQRT_2));
}

#[test]
fn arbitrary_precision_literals_stay_exact_until_scalar_materialization() {
    let e = run(
        "comptime huge = 2 ** 200\nvar reduced: Int = (huge + 1) - huge\nvar wrapped: Int = huge + 7\nvar byte: UInt8 = 256 + 255\nvar exact: Float64 = 3.0 * (4.0 / 3.0 - 1.0)\n",
    );
    assert_eq!(binding(&e, "reduced"), PayloadValue::Int(1));
    assert_eq!(binding(&e, "wrapped"), PayloadValue::Int(7));
    assert_eq!(lane(&binding(&e, "byte"), 0), 255);
    assert_eq!(binding(&e, "exact"), float(1.0));
}

#[test]
fn exact_float_signed_zero_uses_numeric_equality_and_abs() {
    let execution = execute(
        "var equal: Bool = -0.0 == 0.0\nprint(equal)\nvar magnitude: Float64 = abs(-0.0)\n",
    )
    .expect("runtime error");
    assert_eq!(execution.output, "True\n");
    let e = execution.bindings;
    let PayloadValue::Float(magnitude) = binding(&e, "magnitude") else {
        panic!("abs(-0.0) did not materialize as Float64");
    };
    assert_eq!(magnitude, 0.0f64.to_bits());
}

#[test]
fn exact_literals_materialize_at_collection_and_range_boundaries() {
    let e = run(
        "from std.collections.set import Set\nvar xs: List[Int] = [2 ** 64]\nvar unique: Set[Int] = {2 ** 64 + 1, 1}\nvar table: Dict[Int, Int] = {2 ** 64 + 1: 2 ** 64 + 2}\nvar key: Int = 1\nvar found: Int = table.get(key, -1)\nvar total: Int = 0\nfor i in range(2 ** 64 + 2):\n    total += i\n",
    );
    assert_nominal(&binding(&e, "xs"), "List");
    assert_nominal(&binding(&e, "unique"), "Set");
    assert_eq!(binding(&e, "found"), PayloadValue::Int(2));
    assert_eq!(binding(&e, "total"), PayloadValue::Int(1));
}

#[test]
fn integer_division_by_zero_is_zero() {
    // `SIMD.__floordiv__` and `__mod__` are upstream's bodies, which select
    // `0` for an integral zero divisor rather than trapping.
    let e = run("var x: Int = 1 // 0\nvar y: Int = 1 % 0\n");
    assert_eq!(binding(&e, "x"), PayloadValue::Int(0));
    assert_eq!(binding(&e, "y"), PayloadValue::Int(0));
}

#[test]
fn literals_coerce_at_runtime() {
    // 0 materializes to UInt; `u + 1` keeps u a UInt; 3 becomes Float64; 1/2 is 0.5.
    let e = run(
        "var u: UInt = 0\nu = u + 1\nu = u + 1\nvar f: Float64 = 3\nvar half: Float64 = 1 / 2\n",
    );
    assert_eq!(binding(&e, "u"), PayloadValue::UInt(2));
    assert_eq!(binding(&e, "f"), float(3.0));
    assert_eq!(binding(&e, "half"), float(0.5));
}

#[test]
fn uint_accumulates_with_literals_in_a_loop() {
    let e = run("var total: UInt = UInt(0)\nfor i in range(5):\n    total = total + 1\n");
    assert_eq!(binding(&e, "total"), PayloadValue::UInt(5));
}

#[test]
fn float_arithmetic_and_division() {
    let e =
        run("var a: Float64 = 1.5 + 2.0 * 3.0\nvar b: Float64 = 10.0 / 4.0\nvar c: Float64 = -b\n");
    assert_eq!(binding(&e, "a"), float(7.5));
    assert_eq!(binding(&e, "b"), float(2.5));
    assert_eq!(binding(&e, "c"), float(-2.5));
}

#[test]
fn uint_arithmetic_via_conversions() {
    let e = run("var u: UInt = UInt(10)\nu = u - UInt(3)\nvar t: Bool = u == UInt(7)\n");
    assert_eq!(binding(&e, "u"), PayloadValue::UInt(7));
    assert_eq!(binding(&e, "t"), boolean(true));
}

#[test]
fn numeric_conversions_follow_mojo() {
    let e = run(
        "var trunc: Int = Int(Float64(3.9))\nvar widen: Float64 = Float64(3)\nvar frombool: Int = Int(True)\nvar u: UInt = UInt(5)\n",
    );
    assert_eq!(binding(&e, "trunc"), PayloadValue::Int(3)); // truncates toward zero
    assert_eq!(binding(&e, "widen"), float(3.0));
    assert_eq!(binding(&e, "frombool"), PayloadValue::Int(1));
    assert_eq!(binding(&e, "u"), PayloadValue::UInt(5));
}

#[test]
fn float_accumulation_in_a_loop() {
    let e = run("var total: Float64 = 0.0\nfor i in range(4):\n    total = total + 1.5\n");
    assert_eq!(binding(&e, "total"), float(6.0));
}

// --- Assignment ---

#[test]
fn reassignment_updates_the_variable() {
    let e = run("var x: Int = 1\nx = 42\nx = x + 1\n");
    assert_eq!(binding(&e, "x"), PayloadValue::Int(43));
}

#[test]
fn for_loop_accumulates_into_an_outer_variable() {
    // total lives in the function scope; the per-iteration body scope assigns
    // through to it, so the sum survives across iterations.
    let e = run(
        "def sum_to(n: Int) -> Int:\n    var total: Int = 0\n    for i in range(n):\n        total = total + i\n    return total\n\nvar s: Int = sum_to(5)\n",
    );
    assert_eq!(binding(&e, "s"), PayloadValue::Int(10)); // 0+1+2+3+4
}

#[test]
fn while_loop_terminates_via_mutation() {
    let e = run(
        "def count() -> Int:\n    var x: Int = 0\n    while x < 5:\n        x = x + 1\n    return x\n\nvar c: Int = count()\n",
    );
    assert_eq!(binding(&e, "c"), PayloadValue::Int(5));
}

#[test]
fn assignment_in_a_branch_updates_the_enclosing_variable() {
    let e = run(
        "def f(n: Int) -> Int:\n    var r: Int = 0\n    if n > 0:\n        r = 1\n    return r\n\nvar a: Int = f(5)\nvar b: Int = f(-5)\n",
    );
    assert_eq!(binding(&e, "a"), PayloadValue::Int(1));
    assert_eq!(binding(&e, "b"), PayloadValue::Int(0));
}

#[test]
fn var_declaration_and_reassignment_bind_the_variable() {
    // `var x = 1` declares the variable; a bare `x = x + 4` reassigns it.
    let e = run("var x = 1\nx = x + 4\n");
    assert_eq!(binding(&e, "x"), PayloadValue::Int(5));
}

// --- Control flow ---

#[test]
fn if_elif_else_selects_the_right_branch() {
    let e = run(
        "def sign(n: Int) -> Int:\n    if n > 0:\n        return 1\n    elif n < 0:\n        return -1\n    else:\n        return 0\n\nvar pos: Int = sign(5)\nvar neg: Int = sign(-3)\nvar zero: Int = sign(0)\n",
    );
    assert_eq!(binding(&e, "pos"), PayloadValue::Int(1));
    assert_eq!(binding(&e, "neg"), PayloadValue::Int(-1));
    assert_eq!(binding(&e, "zero"), PayloadValue::Int(0));
}

#[test]
fn for_over_range_is_half_open() {
    // member(t, n) == 1 iff t appears in range(n) == 0,1,...,n-1
    let prog = "def member(t: Int, n: Int) -> Int:\n    for i in range(n):\n        if i == t:\n            return 1\n    return 0\n\n";
    let e = run(&format!(
        "{prog}var a: Int = member(0, 5)\nvar b: Int = member(4, 5)\nvar c: Int = member(5, 5)\nvar d: Int = member(-1, 5)\n"
    ));
    assert_eq!(binding(&e, "a"), PayloadValue::Int(1)); // 0 is in range(5)
    assert_eq!(binding(&e, "b"), PayloadValue::Int(1)); // 4 is in range(5)
    assert_eq!(binding(&e, "c"), PayloadValue::Int(0)); // 5 is NOT (upper bound exclusive)
    assert_eq!(binding(&e, "d"), PayloadValue::Int(0)); // -1 is not
}

#[test]
fn range_two_and_three_args_and_negative_step() {
    let prog = "def member(t: Int, a: Int, b: Int, s: Int) -> Int:\n    for i in range(a, b, s):\n        if i == t:\n            return 1\n    return 0\n\n";
    let e = run(&format!(
        "{prog}var asc: Int = member(4, 0, 10, 2)\nvar gap: Int = member(5, 0, 10, 2)\nvar desc: Int = member(3, 5, 0, -1)\nvar past: Int = member(0, 5, 0, -1)\n"
    ));
    assert_eq!(binding(&e, "asc"), PayloadValue::Int(1)); // 4 in 0,2,4,6,8
    assert_eq!(binding(&e, "gap"), PayloadValue::Int(0)); // 5 not in 0,2,4,6,8
    assert_eq!(binding(&e, "desc"), PayloadValue::Int(1)); // 3 in 5,4,3,2,1
    assert_eq!(binding(&e, "past"), PayloadValue::Int(0)); // 0 excluded (stop is exclusive)
}

#[test]
fn continue_skips_to_next_iteration() {
    // Without `continue`, the first iteration would `return 0`.
    let e = run(
        "def first_from(start: Int, n: Int) -> Int:\n    for i in range(n):\n        if i < start:\n            continue\n        return i\n    return -1\n\nvar r: Int = first_from(3, 10)\n",
    );
    assert_eq!(binding(&e, "r"), PayloadValue::Int(3));
}

#[test]
fn break_exits_the_loop_early() {
    // `break` at i == 2 prevents the loop from ever reaching the i == 4 return.
    let e = run(
        "def f(n: Int) -> Int:\n    for i in range(n):\n        if i == 2:\n            break\n        if i == 4:\n            return 99\n    return 7\n\nvar r: Int = f(10)\n",
    );
    assert_eq!(binding(&e, "r"), PayloadValue::Int(7));
}

#[test]
fn break_only_exits_the_innermost_loop() {
    let e = run(
        "def f(n: Int) -> Int:\n    for i in range(n):\n        for j in range(n):\n            if j == 1:\n                break\n            if j == 2:\n                return 99\n    return 7\n\nvar r: Int = f(5)\n",
    );
    assert_eq!(binding(&e, "r"), PayloadValue::Int(7));
}

#[test]
fn while_loop_runs_until_break() {
    // Without `break` this would loop forever; reaching 42 proves it terminated.
    let e =
        run("def f() -> Int:\n    while True:\n        break\n    return 42\n\nvar r: Int = f()\n");
    assert_eq!(binding(&e, "r"), PayloadValue::Int(42));
}

#[test]
fn empty_range_runs_the_body_zero_times() {
    let e = run(
        "def f() -> Int:\n    for i in range(0):\n        return 1\n    return 0\n\nvar r: Int = f()\n",
    );
    assert_eq!(binding(&e, "r"), PayloadValue::Int(0));
}

#[test]
fn loop_runs_the_body_each_iteration() {
    // A `for` accumulates across iterations (loop-var scoping is enforced by the
    // checker; the VM's flat frame is an internal detail, not observed here).
    let e = run("var total: Int = 0\nfor i in range(4):\n    total = total + i\n");
    assert_eq!(binding(&e, "total"), PayloadValue::Int(6));
}

#[test]
fn range_with_zero_step_is_empty() {
    let values = run("var count = 0\nfor i in range(0, 5, 0):\n    count += 1\n");
    assert_eq!(binding(&values, "count"), PayloadValue::Int(0));
}

// --- Parameterization (generics): type-erased at runtime ---

const PAIR: &str = "@fieldwise_init\nstruct Pair[T: Copyable & Movable & Deinitable]:\n    var left: Self.T\n    var right: Self.T\n";

#[test]
fn generic_struct_constructs_and_reads_members() {
    let e = run(&format!(
        "{PAIR}var p: Pair[Int] = Pair(3, 4)\nvar a: Int = p.left\nvar b: Int = p.right\n"
    ));
    assert_eq!(binding(&e, "a"), PayloadValue::Int(3));
    assert_eq!(binding(&e, "b"), PayloadValue::Int(4));
}

#[test]
fn generic_struct_preserves_element_runtime_type() {
    // A `Pair[Float64]` keeps Float64 fields (the float literals materialize).
    let e = run(&format!(
        "{PAIR}var p: Pair[Float64] = Pair(1.5, 2.5)\nvar a: Float64 = p.left\n"
    ));
    assert_eq!(binding(&e, "a"), float(1.5));
}

#[test]
fn generic_constructor_materializes_literal_arguments() {
    // A literal argument to a generic constructor materializes to the solved
    // parameter type on every constructor path — the explicit application,
    // the inferred one, a fieldwise constructor, and an overloaded one — so
    // a `Float64` field never stores the exact literal (`5/2`).
    let src = "struct Box[T: Copyable & Deinitable](Copyable, Movable):\n    var value: Self.T\n\n    def __init__(out self, var value: Self.T):\n        self.value = value^\n\n@fieldwise_init\nstruct Pair[T: Copyable & Deinitable](Copyable, Movable):\n    var left: Self.T\n    var right: Self.T\n\nstruct Many[T: Copyable & Deinitable](Copyable, Movable):\n    var value: Self.T\n\n    def __init__(out self, var value: Self.T):\n        self.value = value^\n\n    def __init__(out self, var value: Self.T, twice: Bool):\n        self.value = value^\n\ndef main():\n    var a = Box[Float64](2.5)\n    var b = Box(2.5)\n    print(a.value, b.value)\n    var p = Pair(1.5, 2.5)\n    var q = Pair[Float64](0.5, 1)\n    print(p.left, p.right, q.left, q.right)\n    var m = Many(7.5, True)\n    var n = Many[Float64](8.5)\n    print(m.value, n.value)\n";
    assert_eq!(output(src), "2.5 2.5\n1.5 2.5 0.5 1.0\n7.5 8.5\n");
}

#[test]
fn display_arguments_convert_at_an_explicitly_bound_parameter() {
    // An explicitly applied struct's displays convert to the bound type,
    // whatever their lengths, and a nested display against a field the
    // bracket closes (`List[Self.C]` at `C = List[Int]`) takes its type.
    let src = "@fieldwise_init\nstruct Two[C: Copyable & Deinitable]:\n    var a: Self.C\n    var b: Self.C\n\n@fieldwise_init\nstruct Wrap[C: Copyable & Deinitable]:\n    var a: List[Self.C]\n    var b: Self.C\n\ndef main():\n    var t = Two[List[Int]]([3, 4], [5])\n    print(len(t.a), len(t.b))\n    var w = Wrap[List[Int]]([[1], [2, 3]], [4])\n    print(len(w.a), len(w.a[1]), len(w.b))\n";
    assert_eq!(output(src), "2 1\n2 2 1\n");
}

#[test]
fn inferred_generic_methods_run_type_erased() {
    let src = "@fieldwise_init\nstruct Factory:\n    var marker: Int\n    @staticmethod\n    def make[T: Copyable](value: T) -> T:\n        return value.copy()\n    def echo[T: Copyable](self, value: T) -> T:\n        return value.copy()\n\ndef main():\n    var factory = Factory(0)\n    print(Factory.make(7), factory.echo(\"ok\"))\n";
    assert_eq!(output(src), "7 ok\n");
}

#[test]
fn generic_target_implicit_conversion_runs_selected_constructor() {
    let src = "struct Box[T: Movable & Deinitable]:\n    var value: Self.T\n    @implicit\n    def __init__(out self, value: Self.T):\n        self.value = value\n\ndef take(value: Box[Int]) -> Int:\n    return value.value\n\ndef main():\n    print(take(42))\n";
    assert_eq!(output(src), "42\n");
}

#[test]
fn generic_function_identity_runs_from_its_template() {
    // `id` is served by its template, which the production pipeline's
    // elaborator instantiates per call.
    let e = run_compiled(
        "def id[T: Copyable & Movable](x: T) -> T:\n    return x.copy()\n\nvar n: Int = id(5)\nvar s: String = id(\"hi\")\nprint(s)\n",
    );
    assert_eq!(binding(&e, "n"), PayloadValue::Int(5));
    assert_nominal(&binding(&e, "s"), "String");
}

#[test]
fn generic_function_over_generic_struct() {
    let e = run(&format!(
        "{PAIR}def first[T: Copyable & Movable & Deinitable](p: Pair[T]) -> T:\n    return p.left.copy()\n\nvar p: Pair[Int] = Pair(10, 20)\nvar x: Int = first(p)\n"
    ));
    assert_eq!(binding(&e, "x"), PayloadValue::Int(10));
}

#[test]
fn generic_struct_method_dispatches() {
    let e = run(
        "@fieldwise_init\nstruct Box[T: Copyable & Movable & Deinitable]:\n    var val: Self.T\n\n    def get(self) -> Self.T:\n        return self.val.copy()\n\nvar b: Box[Int] = Box(7)\nvar g: Int = b.get()\n",
    );
    assert_eq!(binding(&e, "g"), PayloadValue::Int(7));
}

// --- Traits (Phase 1b): type-erased; dispatch is on the conforming struct ---

const QUACK: &str = "trait Quackable:\n    def quack(self) -> String:\n        ...\n\n@fieldwise_init\nstruct Duck(Quackable):\n    var name: String\n\n    def quack(self) -> String:\n        return \"Quack\"\n\ndef make_it_quack[T: Quackable](x: T) -> String:\n    return x.quack()\n";

#[test]
fn bounded_generic_dispatches_to_conforming_struct_method() {
    let actual = output(&format!(
        "{QUACK}var s: String = make_it_quack(Duck(\"Donald\"))\nprint(s)\n"
    ));
    assert_eq!(actual, "Quack\n");
}

#[test]
fn trait_declaration_produces_no_binding() {
    // A trait is a pure compile-time construct — nothing at runtime.
    let e = run("trait Q:\n    def m(self) -> Int:\n        ...\n");
    assert!(
        e.iter().all(|binding| binding.name != "Q"),
        "trait leaked a runtime binding"
    );
}

#[test]
fn self_typed_trait_method_runs() {
    let e = run(
        "trait Eq2:\n    def same(self, other: Self) -> Bool:\n        ...\n\n@fieldwise_init\nstruct P(Eq2):\n    var x: Int\n\n    def same(self, other: Self) -> Bool:\n        return self.x == other.x\n\nvar r: Bool = P(1).same(P(1))\nvar q: Bool = P(1).same(P(2))\n",
    );
    assert_eq!(binding(&e, "r"), boolean(true));
    assert_eq!(binding(&e, "q"), boolean(false));
}

// --- Value parameters + comptime (Phase 2) ---

const FIXEDBUF: &str = "@fieldwise_init\nstruct FixedBuffer[size: Int]:\n    var tag: Int\n\n    def capacity(self) -> Int:\n        return Self.size\n";

#[test]
fn value_parameter_is_reified_and_read_via_self() {
    let e = run(&format!(
        "{FIXEDBUF}var b: FixedBuffer[8] = FixedBuffer[8](3)\nvar c: Int = b.capacity()\n"
    ));
    assert_eq!(binding(&e, "c"), PayloadValue::Int(8));
}

#[test]
fn float_compile_time_parameter_materializes_at_runtime() {
    let src = "def weight[value: Float64]() -> Float64:\n    return value\n\ndef main():\n    print(weight[1.5]())\n";
    assert_eq!(output(src), "1.5\n");
}

#[test]
fn comptime_arithmetic_argument_evaluates() {
    let e = run(&format!(
        "{FIXEDBUF}var b: FixedBuffer[2 + 3] = FixedBuffer[2 + 3](0)\nvar c: Int = b.capacity()\n"
    ));
    assert_eq!(binding(&e, "c"), PayloadValue::Int(5));
}

#[test]
fn value_parameter_function_binds_the_value() {
    let e = run("def doubled[n: Int]() -> Int:\n    return n * 2\n\nvar d: Int = doubled[21]()\n");
    assert_eq!(binding(&e, "d"), PayloadValue::Int(42));
}

#[test]
fn comptime_constant_is_a_runtime_int() {
    let e = run("comptime N = 6 * 7\nvar n: Int = N\n");
    assert_eq!(binding(&e, "n"), PayloadValue::Int(42));
}

// --- SIMD (bit-accurate) ---

#[test]
fn simd_construction_add_and_index() {
    let e = run(
        "var v: SIMD[DType.int32, 4] = SIMD[DType.int32, 4](1, 2, 3, 4)\nvar w: SIMD[DType.int32, 4] = v + v\nvar lane: Int32 = w[2]\n",
    );
    assert_eq!(shown(&e, "w"), "[2, 4, 6, 8]");
    assert_eq!(shown(&e, "lane"), "6");
}

#[test]
fn simd_splat_and_multiply() {
    let e = run(
        "var v: SIMD[DType.int32, 4] = SIMD[DType.int32, 4](5)\nvar w: SIMD[DType.int32, 4] = v * v\nvar lane: Int32 = w[0]\n",
    );
    assert_eq!(shown(&e, "lane"), "25");
}

#[test]
fn int8_arithmetic_wraps_bit_accurately() {
    // 100 + 100 = 200, which wraps to -56 in signed int8.
    let e = run(
        "var v: SIMD[DType.int8, 2] = SIMD[DType.int8, 2](100)\nvar w: SIMD[DType.int8, 2] = v + v\nvar lane: Int8 = w[0]\n",
    );
    assert_eq!(shown(&e, "lane"), "-56");
}

#[test]
fn uint8_arithmetic_wraps_bit_accurately() {
    // 255 + 1 = 0 in uint8.
    let e = run(
        "var v: SIMD[DType.uint8, 2] = SIMD[DType.uint8, 2](255)\nvar w: SIMD[DType.uint8, 2] = v + SIMD[DType.uint8, 2](1)\nvar lane: UInt8 = w[0]\n",
    );
    assert_eq!(shown(&e, "lane"), "0");
}

#[test]
fn byte_alias_materializes_as_uint8() {
    let execution = run("var byte: Byte = 255\n");
    assert_eq!(shown(&execution, "byte"), "255");
}

#[test]
fn simd_dtype_cast_wraps_and_truncates() {
    let e = run(
        "var v = SIMD[DType.int32, 4](1, -2, 3, -300)\nvar u = v.cast[DType.uint8]()\nvar f = SIMD[DType.float32, 2](2.9, -3.9)\nvar t = f.cast[DType.int32]()\nvar s: Int8 = Byte(200).cast[DType.int8]()\n",
    );
    // Two's-complement wrap: -2 -> 254, -300 -> 212 in uint8.
    assert_eq!(shown(&e, "u"), "[1, 254, 3, 212]");
    // Float-to-int truncates toward zero.
    assert_eq!(shown(&e, "t"), "[2, -3]");
    assert_eq!(shown(&e, "s"), "-56");
}

#[test]
fn simd_int_lanes_wrap_at_64_bits() {
    // `DType.int` lanes are the native 64-bit `Int`: multi-lane arithmetic
    // wraps at 64 bits exactly like the canonical scalar.
    let e = run(
        "var big = SIMD[DType.int, 2](9223372036854775807, 1)\nvar sum = big + SIMD[DType.int, 2](1, 1)\nvar prod = big * big\nvar shifted = SIMD[DType.int, 2](1, -1) << 63\nvar total: Int = (big + 1).reduce_add()\n",
    );
    assert_eq!(shown(&e, "sum"), "[-9223372036854775808, 2]");
    assert_eq!(shown(&e, "prod"), "[1, 1]");
    assert_eq!(
        shown(&e, "shifted"),
        "[-9223372036854775808, -9223372036854775808]"
    );
    assert_eq!(shown(&e, "total"), "-9223372036854775806");
}

#[test]
fn width_one_simd_operand_splats_across_a_vector() {
    // A width-1 SIMD value (an `Int32`-typed scalar) beside a multi-lane
    // vector splats like a bare scalar instead of narrowing the result.
    let actual = output(
        "def bump(v: SIMD[DType.int32, 4], by: Int32) -> SIMD[DType.int32, 4]:\n    return v + by\n\ndef main():\n    var v = SIMD[DType.int32, 4](1, 2, 3, 4)\n    var k: Int32 = 10\n    print(bump(v, k), k - v, v * k, v.lt(k), v.gt(k).select(v, k))\n",
    );
    assert_eq!(
        actual,
        "[11, 12, 13, 14] [9, 8, 7, 6] [10, 20, 30, 40] [True, True, True, True] [10, 10, 10, 10]\n"
    );
}

#[test]
fn simd_shuffle_gathers_lanes() {
    let e = run(
        "var v = SIMD[DType.int32, 4](10, 20, 30, 40)\nvar r = v.shuffle[3, 2, 1, 0]()\nvar pair = v.slice[2, offset=1]()\nvar m = v.lt(SIMD[DType.int32, 4](25, 25, 25, 25)).shuffle[3, 2, 1, 0]()\nvar rejoined = v.slice[2]().join(v.slice[2, offset=2]())\n",
    );
    assert_eq!(shown(&e, "r"), "[40, 30, 20, 10]");
    assert_eq!(shown(&e, "pair"), "[20, 30]");
    assert_eq!(shown(&e, "m"), "[False, False, True, True]");
    assert_eq!(shown(&e, "rejoined"), "[10, 20, 30, 40]");
}

#[test]
fn simd_negation_select_and_reductions_execute() {
    let e = run(
        "var v = SIMD[DType.int32, 4](1, 2, 3, 4)\nvar n = -v\nvar m = v.lt(SIMD[DType.int32, 4](3, 3, 3, 3))\nvar blended = m.select(v, -v)\nvar total = v.reduce_add()\nvar product = v.reduce_mul()\nvar wrapped = SIMD[DType.uint8, 2](200, 100).reduce_add()\nvar all_set = m.reduce_and()\nvar any_set = m.reduce_or()\nvar canon: Int = SIMD[DType.int, 2](5, 6).reduce_add()\n",
    );
    assert_eq!(shown(&e, "n"), "[-1, -2, -3, -4]");
    assert_eq!(shown(&e, "blended"), "[1, 2, -3, -4]");
    assert_eq!(shown(&e, "total"), "10");
    assert_eq!(shown(&e, "product"), "24");
    // 200 + 100 wraps at the uint8 element width.
    assert_eq!(shown(&e, "wrapped"), "44");
    assert_eq!(binding(&e, "all_set"), boolean(false));
    assert_eq!(binding(&e, "any_set"), boolean(true));
    // A DType.int reduction is the canonical native Int.
    assert_eq!(binding(&e, "canon"), PayloadValue::Int(11));
}

#[test]
fn runtime_scalar_conversions_wrap_bit_accurately() {
    // 300 wraps to 44 in uint8; a byte widens exactly into int32; an integer
    // converts numerically into a float lane.
    let e = run(
        "var i = 300\nvar b: Byte = Byte(i)\nvar n: Int32 = Int32(Byte(200))\nvar f: Float32 = Float32(i)\nvar v: SIMD[DType.uint8, 2] = SIMD[DType.uint8, 2](Byte(i), 259)\n",
    );
    assert_eq!(shown(&e, "b"), "44");
    assert_eq!(shown(&e, "n"), "200");
    assert_eq!(shown(&e, "f"), "300.0");
    assert_eq!(shown(&e, "v"), "[44, 3]");
}

#[test]
fn scalar_dtype_construction_wraps_and_canonicalizes() {
    // `Scalar[DType.x](arg)` is width-1 SIMD construction: non-canonical
    // dtypes wrap at the element width, while `DType.int`/`DType.float64`
    // canonicalize to the native scalars.
    let e = run(
        "var b: UInt8 = Scalar[DType.uint8](300)\nvar f: Float64 = Scalar[DType.float64](3)\nvar i: Int = Scalar[DType.int](41 + 1)\n",
    );
    assert_eq!(shown(&e, "b"), "44");
    assert_eq!(binding(&e, "f"), float(3.0));
    assert_eq!(binding(&e, "i"), PayloadValue::Int(42));
}

#[test]
fn simd_comparison_yields_bool_mask() {
    let e = run(
        "var v: SIMD[DType.int32, 4] = SIMD[DType.int32, 4](1, 2, 3, 4)\nvar w: SIMD[DType.int32, 4] = SIMD[DType.int32, 4](4, 3, 2, 1)\nvar m: SIMD[DType.bool, 4] = v.lt(w)\n",
    );
    assert_eq!(shown(&e, "m"), "[True, True, False, False]");
}

#[test]
fn float32_division() {
    let e = run(
        "var v: SIMD[DType.float32, 2] = SIMD[DType.float32, 2](3.0, 1.0)\nvar w: SIMD[DType.float32, 2] = v / SIMD[DType.float32, 2](2.0)\n",
    );
    assert_eq!(shown(&e, "w"), "[1.5, 0.5]");
}

#[test]
fn literal_splats_into_simd_operator() {
    let e = run(
        "var v: SIMD[DType.int32, 4] = SIMD[DType.int32, 4](1, 2, 3, 4)\nvar w: SIMD[DType.int32, 4] = v + 100\n",
    );
    assert_eq!(shown(&e, "w"), "[101, 102, 103, 104]");
}

#[test]
fn simd_lane_index_out_of_range_is_runtime_error() {
    let err = run_err(
        "var v: SIMD[DType.int32, 2] = SIMD[DType.int32, 2](1, 2)\nvar bad: Int32 = v[5]\n",
    );
    assert!(matches!(err, RuntimeError::TypeError(_)), "got {err:?}");
}

// --- Exceptions ---

#[test]
fn try_catches_a_raised_error() {
    let actual = output(
        "var out: String = \"none\"\ntry:\n    raise Error(\"boom\")\nexcept e:\n    out = \"caught\"\nprint(out)\n",
    );
    assert_eq!(actual, "caught\n");
}

#[test]
fn else_runs_only_without_error_and_finally_always() {
    let ok = output(
        "var log: String = \"\"\ntry:\n    log = log + \"T\"\nexcept e:\n    log = log + \"C\"\nelse:\n    log = log + \"E\"\nfinally:\n    log = log + \"F\"\nprint(log)\n",
    );
    assert_eq!(ok, "TEF\n"); // try, else, finally
    let caught = output(
        "var log: String = \"\"\ntry:\n    raise \"x\"\nexcept e:\n    log = log + \"C\"\nelse:\n    log = log + \"E\"\nfinally:\n    log = log + \"F\"\nprint(log)\n",
    );
    assert_eq!(caught, "CF\n"); // except, finally (no else)
}

#[test]
fn raise_propagates_across_a_function_call() {
    let actual = output(
        "def boom() raises -> Int:\n    raise \"deep\"\n    return 0\n\nvar out: String = \"none\"\ntry:\n    var y: Int = boom()\nexcept e:\n    out = \"propagated\"\nprint(out)\n",
    );
    assert_eq!(actual, "propagated\n");
}

#[test]
fn raising_method_is_caught_at_runtime() {
    let actual = output(
        "@fieldwise_init\nstruct Bomb:\n    var code: Int\n    def explode(self) raises -> Int:\n        raise \"boom\"\n\ndef main():\n    var bomb = Bomb(7)\n    try:\n        var ignored = bomb.explode()\n    except error:\n        print(\"caught\")\n",
    );
    assert_eq!(actual, "caught\n");
}

#[test]
fn typed_error_value_is_preserved_and_bound_by_except() {
    let actual = output(
        "@fieldwise_init\nstruct ValidationError:\n    var field: String\n    var reason: String\n\ndef validate() raises ValidationError -> Int:\n    raise ValidationError(\"name\", \"empty\")\n\ndef main():\n    try:\n        var ignored = validate()\n    except error:\n        print(error.field, error.reason)\n",
    );
    assert_eq!(actual, "name empty\n");
}

/// A `try` binds the common type its body's raises unify to, each other
/// raise converting to it where it raises, as upstream's
/// `finalizeErrorSlots` does; `raise 7` raises an `Int`. The pin prints the
/// same lines. Natively a caught typed error with fields stops the backend
/// (R2093), so these shapes are pinned here rather than in `assets/ok`.
#[test]
fn try_binds_the_typed_common_type_its_raises_unify_to() {
    let actual = output(
        r#"@fieldwise_init
struct AErr(Writable):
    var code: Int

@fieldwise_init
struct BErr(Writable):
    var msg: String

struct CErr(Writable):
    var code: Int

    @implicit
    def __init__(out self, a: AErr):
        self.code = a.code + 100

    def __init__(out self, *, code: Int):
        self.code = code

    def write_to(self, mut writer: Some[Writer]):
        writer.write("CErr(", self.code, ")")

def fa() raises AErr:
    raise AErr(1)

def fb() raises BErr:
    raise BErr("b")

def fc() raises CErr:
    raise CErr(code=5)

def fi() raises Int:
    raise 7

def main():
    try:
        fa()
        fc()
    except e:
        var c: CErr = e^
        print(c.code)
    try:
        fc()
        fa()
    except e:
        var c: CErr = e^
        print(c.code)
    try:
        fi()
        raise 3
    except e:
        var n: Int = e
        print(n)
    try:
        raise 7
    except e:
        var n: Int = e
        print(n + 1)
    try:
        try:
            fa()
        except e:
            print("inner", e.code)
            raise e^
        fb()
    except e:
        print(e)
"#,
    );
    assert_eq!(actual, "101\n5\n7\n8\ninner 1\nAErr(code=1)\n");
}

/// Typed `except` clauses route each raise to the first clause whose type
/// its error converts to, the `@implicit` constructor included, with the
/// binding converted and mutable, and a catch-all takes the rest, as the
/// pin does (`assets/ok/try_typed_except_clauses.mojo` pins the fieldless
/// shapes natively).
#[test]
fn typed_except_clauses_route_errors_with_fields() {
    let actual = output(
        r#"@fieldwise_init
struct AErr(Writable):
    var code: Int

@fieldwise_init
struct BErr(Writable):
    var msg: String

struct CErr(Writable):
    var code: Int

    @implicit
    def __init__(out self, a: AErr):
        self.code = a.code + 100

    def __init__(out self, *, code: Int):
        self.code = code

    def write_to(self, mut writer: Some[Writer]):
        writer.write("CErr(", self.code, ")")

def fa() raises AErr:
    raise AErr(1)

def fb() raises BErr:
    raise BErr("b")

def fi() raises Int:
    raise 7

def run(k: Int):
    try:
        if k == 0:
            fa()
        elif k == 1:
            fb()
        else:
            fi()
    except BErr as e:
        print("B", e.msg)
    except CErr as c:
        c.code += 1
        print("C", c.code)
    except as rest:
        print("rest", rest)

def main():
    for k in range(3):
        run(k)
    try:
        try:
            fa()
        except AErr as e:
            e.code += 10
            print("A", e.code)
            raise BErr("from handler")
    except BErr as e:
        print("outer", e.msg)
"#,
    );
    assert_eq!(actual, "C 102\nB b\nrest 7\nA 11\nouter from handler\n");
}

#[test]
fn parametric_error_effect_erases_to_never_for_nonraising_callback() {
    let actual = output(
        "def run_action[E: AnyType](action: def() raises E thin -> Int) raises E -> Int:\n    return action()\n\ndef safe() -> Int:\n    return 9\n\ndef main():\n    print(run_action(safe))\n",
    );
    assert_eq!(actual, "9\n");
}

#[test]
fn reraise_with_transfer_sigil() {
    let actual = output(
        "var out: String = \"none\"\ntry:\n    try:\n        raise \"inner\"\n    except e:\n        raise e^\nexcept e2:\n    out = \"reraised\"\nprint(out)\n",
    );
    assert_eq!(actual, "reraised\n");
}

#[test]
fn uncaught_raise_is_a_runtime_error() {
    let err = run_err("def main() raises:\n    raise \"unhandled\"\n");
    assert!(matches!(err, RuntimeError::Raised(_)), "{err:?}");
    assert_eq!(err.to_string(), "unhandled error: unhandled");
}

#[test]
fn uncaught_raise_propagates_across_a_call() {
    let err = run_err(
        "def f() raises -> Int:\n    raise \"from f\"\n    return 0\n\ndef main() raises:\n    var z: Int = f()\n",
    );
    assert!(matches!(err, RuntimeError::Raised(_)), "{err:?}");
    assert_eq!(err.to_string(), "unhandled error: from f");
}

// --- print ---

#[test]
fn print_writes_to_the_output_buffer() {
    let e = output("print(\"Hello, mojito!\")\n");
    assert_eq!(e, "Hello, mojito!\n");
}

#[test]
fn print_joins_multiple_args_with_spaces() {
    let e = output("var a: Int = 2\nprint(a, \"+\", 3, \"=\", a + 3)\n");
    assert_eq!(e, "2 + 3 = 5\n");
}

#[test]
fn print_accumulates_across_calls_and_loops() {
    let e = output("for i in range(3):\n    print(\"i =\", i)\n");
    assert_eq!(e, "i = 0\ni = 1\ni = 2\n");
}

#[test]
fn empty_print_writes_a_blank_line() {
    let e = output("print()\nprint(\"x\")\n");
    assert_eq!(e, "\nx\n");
}

#[test]
fn print_displays_structs_and_simd() {
    let e = output(
        "@fieldwise_init\nstruct P(Writable):\n    var x: Int\n    var y: Int\n    def write_to(self, mut writer: Some[Writer]):\n        writer.write(\"P(\", self.x, \", \", self.y, \")\")\n\nprint(P(1, 2))\nprint(SIMD[DType.int32, 4](1, 2, 3, 4))\n",
    );
    assert_eq!(e, "P(1, 2)\n[1, 2, 3, 4]\n");
}

/// Integer display runs `SIMD.write_to`'s stdlib `_write_int`, so the
/// corners a hand-written digit loop gets wrong are pinned here: zero,
/// the sign, `Int.min` (whose magnitude has no `Int` reading), and `UInt.max`.
#[test]
fn integer_display_covers_the_digit_loop_corners() {
    let e = output(concat!(
        "var least: Int = -9223372036854775807 - 1\n",
        "var most: UInt = UInt(18446744073709551615)\n",
        "print(0, 9, -9, 10, -10, 1234567890)\n",
        "print(least, most)\n",
        "print(String(least), String(most))\n",
        "print(repr(least), repr(most))\n",
    ));
    assert_eq!(
        e,
        concat!(
            "0 9 -9 10 -10 1234567890\n",
            "-9223372036854775808 18446744073709551615\n",
            "-9223372036854775808 18446744073709551615\n",
            "Int(-9223372036854775808) UInt(18446744073709551615)\n",
        )
    );
}

// --- Builtins: StringLiteral / abs / min / max / round / len ---

#[test]
fn string_builtin_stringifies_and_concatenates() {
    // `String(x)` materializes the nominal struct; the literal-lhs concat
    // converts and dispatches the struct's `__add__`. Observable text is
    // pinned through print (the Writable path).
    let printed = output(
        "var msg: String = \"n = \" + String(42)\nvar f: String = String(3.5)\nprint(msg)\nprint(f)\n",
    );
    assert_eq!(printed, "n = 42\n3.5\n");
}

#[test]
fn abs_of_numbers() {
    let e = run("var a: Int = abs(-7)\nvar b: Float64 = abs(-2.5)\nvar c: UInt = abs(UInt(4))\n");
    assert_eq!(binding(&e, "a"), PayloadValue::Int(7));
    assert_eq!(binding(&e, "b"), float(2.5));
    assert_eq!(binding(&e, "c"), PayloadValue::UInt(4));
}

#[test]
fn min_max_promote_and_compare() {
    let e = run("var lo: Int = min(8, 3)\nvar hi: Int = max(8, 3)\nvar f: Float64 = max(1.0, 2)\n");
    assert_eq!(binding(&e, "lo"), PayloadValue::Int(3));
    assert_eq!(binding(&e, "hi"), PayloadValue::Int(8));
    assert_eq!(binding(&e, "f"), float(2.0));
}

#[test]
fn round_rounds_to_nearest() {
    let e = run(
        "var a: Float64 = round(3.7)\nvar b: Float64 = round(2.4)\nvar c: Float64 = round(1 / 2)\n",
    );
    assert_eq!(binding(&e, "a"), float(4.0));
    assert_eq!(binding(&e, "b"), float(2.0));
    assert_eq!(binding(&e, "c"), float(0.0)); // 0.5 rounds half to even
}

#[test]
fn byte_length_of_string() {
    let e = run(
        "var n: Int = String(\"hello\").byte_length()\nvar z: Int = String(\"\").byte_length()\n",
    );
    assert_eq!(binding(&e, "n"), PayloadValue::Int(5));
    assert_eq!(binding(&e, "z"), PayloadValue::Int(0));
}

// --- List (Step 1: construction / read / iterate / len) ---

#[test]
fn list_len_and_index() {
    let e = run(
        "var xs: List[Int] = [10, 20, 30]\nvar n: Int = len(xs)\nvar a: Int = xs[0]\nvar b: Int = xs[2]\n",
    );
    assert_eq!(binding(&e, "n"), PayloadValue::Int(3));
    assert_eq!(binding(&e, "a"), PayloadValue::Int(10));
    assert_eq!(binding(&e, "b"), PayloadValue::Int(30));
}

#[test]
fn list_iteration_accumulates() {
    let e = run(
        "var xs: List[Int] = [1, 2, 3, 4]\nvar sum: Int = 0\nfor x in xs:\n    sum = sum + x\n",
    );
    assert_eq!(binding(&e, "sum"), PayloadValue::Int(10));
}

#[test]
fn inferred_list_promotes_numeric_elements() {
    let e =
        run("var xs: List[Float64] = [1, 2.0, 3]\nvar a = xs[0]\nvar b = xs[1]\nvar c = xs[2]\n");
    assert_nominal(&binding(&e, "xs"), "List");
    assert_eq!(binding(&e, "a"), float(1.0));
    assert_eq!(binding(&e, "b"), float(2.0));
    assert_eq!(binding(&e, "c"), float(3.0));
}

#[test]
fn list_assignment_is_a_copy() {
    // `var b = a.copy()` copies; the two are equal but independent values
    // (a bare `var b = a` needs `ImplicitlyCopyable`, which `List` is not).
    let e = run(
        "var a: List[Int] = [1, 2, 3]\nvar b: List[Int] = a.copy()\nvar a0 = a[0]\nvar b0 = b[0]\nvar an = len(a)\nvar bn = len(b)\n",
    );
    assert_nominal(&binding(&e, "a"), "List");
    assert_nominal(&binding(&e, "b"), "List");
    assert_eq!(binding(&e, "a0"), binding(&e, "b0"));
    assert_eq!(binding(&e, "an"), binding(&e, "bn"));
}

#[test]
fn list_index_out_of_range_is_a_runtime_error() {
    // An out-of-bounds index aborts, as the pinned Mojo does; the VM and the
    // native backend agree on the category (assets/runtime_error/
    // list_out_of_range.mojo).
    let err = run_err("var xs: List[Int] = [1, 2]\nvar y: Int = xs[5]\n");
    assert!(matches!(err, RuntimeError::Abort(_)), "got {err:?}");
}

// --- List (Steps 2 & 3: index-assign, append, pop) ---

#[test]
fn append_builds_a_list_in_a_loop() {
    let e = run(
        "var xs: List[Int] = List[Int]()\nfor i in range(5):\n    xs.append(i * i)\nvar total: Int = 0\nfor x in xs:\n    total = total + x\n",
    );
    assert_nominal(&binding(&e, "xs"), "List");
    assert_eq!(binding(&e, "total"), PayloadValue::Int(30));
}

#[test]
fn index_assignment_mutates_in_place() {
    let e = run("var xs: List[Int] = [10, 20, 30]\nxs[1] = 99\nvar observed = xs[1]\n");
    assert_nominal(&binding(&e, "xs"), "List");
    assert_eq!(binding(&e, "observed"), PayloadValue::Int(99));
}

#[test]
fn pop_returns_and_shrinks() {
    let e = run(
        "var xs: List[Int] = [1, 2, 3]\nvar last: Int = xs.pop()\nvar remaining = len(xs)\nvar first = xs[0]\nvar second = xs[1]\n",
    );
    assert_eq!(binding(&e, "last"), PayloadValue::Int(3));
    assert_nominal(&binding(&e, "xs"), "List");
    assert_eq!(binding(&e, "remaining"), PayloadValue::Int(2));
    assert_eq!(binding(&e, "first"), PayloadValue::Int(1));
    assert_eq!(binding(&e, "second"), PayloadValue::Int(2));
}

#[test]
fn list_copy_is_independent_under_mutation() {
    // The crux of value semantics: mutating the copy must not touch the original.
    let e = run(
        "var a: List[Int] = [1, 2, 3]\nvar b: List[Int] = a.copy()\nb.append(4)\nvar an = len(a)\nvar bn = len(b)\nvar blast = b[3]\n",
    );
    assert_nominal(&binding(&e, "a"), "List");
    assert_nominal(&binding(&e, "b"), "List");
    assert_eq!(binding(&e, "an"), PayloadValue::Int(3));
    assert_eq!(binding(&e, "bn"), PayloadValue::Int(4));
    assert_eq!(binding(&e, "blast"), PayloadValue::Int(4));
}

#[test]
fn pop_from_empty_list_is_a_runtime_error() {
    let err = run_err("var xs: List[Int] = List[Int]()\nvar y: Int = xs.pop()\n");
    assert!(matches!(err, RuntimeError::TypeError(_)), "got {err:?}");
}

// --- List (more methods) ---

#[test]
fn insert_and_remove_and_pop_index() {
    let e = run(
        "var xs: List[Int] = [1, 2, 3]\nxs.insert(1, 99)\nvar mid: Int = xs.pop(2)\nxs.remove(99)\nvar remaining = len(xs)\nvar first = xs[0]\nvar second = xs[1]\n",
    );
    assert_eq!(binding(&e, "mid"), PayloadValue::Int(2)); // [1,99,2,3], pop(2) -> 2
    assert_nominal(&binding(&e, "xs"), "List");
    assert_eq!(binding(&e, "remaining"), PayloadValue::Int(2));
    assert_eq!(binding(&e, "first"), PayloadValue::Int(1));
    assert_eq!(binding(&e, "second"), PayloadValue::Int(3));
}

#[test]
fn reverse_clear_extend() {
    let e = run(
        "var a: List[Int] = [1, 2, 3]\na.reverse()\nvar b: List[Int] = [4, 5]\na.extend(b^)\nvar n: Int = len(a)\nvar last: Int = a.pop()\na.clear()\nvar empty: Int = len(a)\n",
    );
    assert_eq!(binding(&e, "n"), PayloadValue::Int(5)); // [3,2,1,4,5]
    assert_eq!(binding(&e, "last"), PayloadValue::Int(5));
    assert_eq!(binding(&e, "empty"), PayloadValue::Int(0));
}

#[test]
fn count_and_index() {
    let e = run(
        "var xs: List[Int] = [5, 7, 5, 9, 5]\nvar c: Int = xs.count(5)\nvar i: Int = xs.try_index(9).or_else(-1)\n",
    );
    assert_eq!(binding(&e, "c"), PayloadValue::Int(3));
    assert_eq!(binding(&e, "i"), PayloadValue::Int(3));
}

#[test]
fn remove_coerces_the_search_value() {
    // remove(2) on a Float64 list matches 2.0.
    let e = run(
        "var xs: List[Float64] = [1.0, 2.0, 3.0]\nxs.remove(2)\nvar n = len(xs)\nvar last = xs[1]\n",
    );
    assert_nominal(&binding(&e, "xs"), "List");
    assert_eq!(binding(&e, "n"), PayloadValue::Int(2));
    assert_eq!(binding(&e, "last"), float(3.0));
}

#[test]
fn bundled_list_remove_absent_value_is_a_noop() {
    // Mojito's bundled List currently provides this convenience extension;
    // current Mojo's List has no `remove` member, so this is not a parity claim.
    let values = run("var xs: List[Int] = [1, 2]\nxs.remove(9)\nvar count = len(xs)\n");
    assert_eq!(binding(&values, "count"), PayloadValue::Int(2));
}

// --- Membership: in / not in ---

#[test]
fn list_membership_and_not_in() {
    let e = run(
        "var xs: List[Int] = [1, 2, 3]\nvar a: Bool = 2 in xs\nvar b: Bool = 5 in xs\nvar c: Bool = 5 not in xs\n",
    );
    assert_eq!(binding(&e, "a"), boolean(true));
    assert_eq!(binding(&e, "b"), boolean(false));
    assert_eq!(binding(&e, "c"), boolean(true));
}

#[test]
fn string_substring_membership() {
    let e = run(
        "var s: String = \"hello\"\nvar a: Bool = \"ell\" in s\nvar b: Bool = \"z\" not in s\n",
    );
    assert_eq!(binding(&e, "a"), boolean(true));
    assert_eq!(binding(&e, "b"), boolean(true));
}

#[test]
fn membership_coerces_numeric_search_value() {
    let e = run("var xs: List[Float64] = [1.0, 2.0, 3.0]\nvar a: Bool = 2 in xs\n");
    assert_eq!(binding(&e, "a"), boolean(true));
}

#[test]
fn not_in_drives_a_dedup_loop() {
    let e = run(
        "var xs: List[Int] = [3, 1, 4, 1, 5, 9, 4]\nvar seen: List[Int] = List[Int]()\nfor x in xs:\n    if x not in seen:\n        seen.append(x)\nvar count = len(seen)\nvar first = seen[0]\nvar second = seen[1]\nvar third = seen[2]\nvar fourth = seen[3]\nvar fifth = seen[4]\n",
    );
    assert_nominal(&binding(&e, "seen"), "List");
    assert_eq!(binding(&e, "count"), PayloadValue::Int(5));
    assert_eq!(binding(&e, "first"), PayloadValue::Int(3));
    assert_eq!(binding(&e, "second"), PayloadValue::Int(1));
    assert_eq!(binding(&e, "third"), PayloadValue::Int(4));
    assert_eq!(binding(&e, "fourth"), PayloadValue::Int(5));
    assert_eq!(binding(&e, "fifth"), PayloadValue::Int(9));
}

// --- Member-write: place assignment + mut self ---

const EPT: &str = "@fieldwise_init\nstruct Point(Copyable):\n    var x: Int\n    var y: Int\n    def __init__(out self, *, copy: Self):\n        self.x = copy.x\n        self.y = copy.y\n\n";

#[test]
fn field_write_mutates_in_place() {
    let e = run(&format!(
        "{EPT}var p: Point = Point(1, 2)\np.x = 10\np.y = p.x + 5\n"
    ));
    assert_eq!(
        binding(&e, "p"),
        PayloadValue::Struct {
            name: "Point".to_string(),
            fields: [("x", 10), ("y", 15)]
                .map(|(name, value)| PayloadValueField {
                    name: name.to_string(),
                    value: PayloadValue::Int(value),
                })
                .to_vec(),
        }
    );
}

#[test]
fn field_write_is_independent_across_copies() {
    // Value semantics: mutating a copy leaves the original unchanged.
    let e = run(&format!(
        "{EPT}var p: Point = Point(1, 2)\nvar q: Point = p.copy()\nq.x = 100\n"
    ));
    let px = match binding(&e, "p") {
        PayloadValue::Struct { fields, .. } => fields[0].value.clone(),
        _ => panic!(),
    };
    let qx = match binding(&e, "q") {
        PayloadValue::Struct { fields, .. } => fields[0].value.clone(),
        _ => panic!(),
    };
    assert_eq!(px, PayloadValue::Int(1));
    assert_eq!(qx, PayloadValue::Int(100));
}

#[test]
fn write_to_a_field_of_a_copied_list_element_then_store_it_back() {
    let e = run(&format!(
        "{EPT}var ps: List[Point] = [Point(1, 1), Point(2, 2)]\nvar updated: Point = ps[1].copy()\nupdated.x = 99\nps[1] = updated^\nvar observed = ps[1].x\n"
    ));
    assert_nominal(&binding(&e, "ps"), "List");
    assert_eq!(binding(&e, "observed"), PayloadValue::Int(99));
}

#[test]
fn mut_self_method_persists_mutation() {
    let e = run(
        "@fieldwise_init\nstruct Counter:\n    var n: Int\n\n    def inc(mut self):\n        self.n = self.n + 1\n\n    def add(mut self, k: Int):\n        self.n = self.n + k\n\nvar c: Counter = Counter(0)\nc.inc()\nc.inc()\nc.add(10)\nvar total: Int = c.n\n",
    );
    assert_eq!(binding(&e, "total"), PayloadValue::Int(12));
}

#[test]
fn method_mut_param_writes_back_to_caller() {
    // A method's ordinary `mut` parameter mutates the caller's argument in place
    // (reference semantics), like a free-function `mut` parameter.
    let e = run(
        "@fieldwise_init\nstruct C:\n    var n: Int\n\n    def add_into(self, mut dest: C):\n        dest.n = dest.n + self.n\n\nvar a: C = C(3)\nvar b: C = C(10)\na.add_into(b)\na.add_into(b)\nvar total: Int = b.n\n",
    );
    assert_eq!(binding(&e, "total"), PayloadValue::Int(16));
}

#[test]
fn list_method_through_a_field() {
    let e = run(
        "@fieldwise_init\nstruct Bag:\n    var items: List[Int]\n\nvar b: Bag = Bag([1, 2])\nb.items.append(3)\nb.items[0] = 9\nvar n: Int = len(b.items)\nvar first = b.items[0]\nvar last = b.items[2]\n",
    );
    assert_eq!(binding(&e, "n"), PayloadValue::Int(3));
    assert_eq!(binding(&e, "first"), PayloadValue::Int(9));
    assert_eq!(binding(&e, "last"), PayloadValue::Int(3));
    let items = match binding(&e, "b") {
        PayloadValue::Struct { fields, .. } => fields[0].value.clone(),
        _ => panic!(),
    };
    assert_nominal(&items, "List");
}

// --- Augmented assignment ---

#[test]
fn augmented_assignment_arithmetic() {
    let e = run("var i: Int = 10\ni += 5\ni -= 2\ni *= 3\ni //= 4\ni %= 7\ni **= 2\n");
    assert_eq!(binding(&e, "i"), PayloadValue::Int(4));
    assert_eq!(
        output("var s: String = \"a\"\ns += \"bc\"\nprint(s)\n"),
        "abc\n"
    );
}

#[test]
fn augmented_assignment_on_field_and_mut_self_with_explicit_list_writeback() {
    let e = run(
        "@fieldwise_init\nstruct Counter:\n    var n: Int\n\n    def bump(mut self, k: Int):\n        self.n += k\n\nvar c: Counter = Counter(0)\nc.n += 100\nc.bump(5)\nvar xs: List[Int] = [1, 2, 3]\nvar middle = xs[1]\nmiddle += 10\nxs[1] = middle\nvar observed = xs[1]\n",
    );
    let n = match binding(&e, "c") {
        PayloadValue::Struct { fields, .. } => fields[0].value.clone(),
        _ => panic!(),
    };
    assert_eq!(n, PayloadValue::Int(105));
    assert_nominal(&binding(&e, "xs"), "List");
    assert_eq!(binding(&e, "observed"), PayloadValue::Int(12));
}

#[test]
fn augmented_assignment_evaluates_the_place_once() {
    // `lanes[idx(1)] += 5` must call `idx` exactly once (single read-modify-write) —
    // observed via `idx`'s single `print`.
    let out = output(
        "def idx(i: Int) -> Int:\n    print(\"idx\", i)\n    return i\n\ndef main():\n    var lanes = SIMD[DType.int32, 4](10, 20, 30, 40)\n    lanes[idx(1)] += 5\n    print(lanes[0], lanes[1], lanes[2])\n",
    );
    assert_eq!(out, "idx 1\n10 25 30\n");
}

// --- SIMD lane writes ---

fn lane(v: &PayloadValue, i: usize) -> i128 {
    match v.lanes() {
        Some((_, lanes)) if let CtLane::Int(lane) = lanes[i] => lane,
        _ => panic!("not an int SIMD"),
    }
}

#[test]
fn simd_lane_write_scalar_and_splat_and_aug() {
    let e = run(
        "var v: SIMD[DType.int32, 4] = SIMD[DType.int32, 4](1, 2, 3, 4)\nv[0] = 10\nv[1] = Int32(20)\nv[2] += 100\n",
    );
    let v = binding(&e, "v");
    assert_eq!(lane(&v, 0), 10);
    assert_eq!(lane(&v, 1), 20);
    assert_eq!(lane(&v, 2), 103);
    assert_eq!(lane(&v, 3), 4);
}

#[test]
fn simd_lane_write_wraps_to_element_width() {
    // int8: 200 wraps to -56.
    let e = run("var b: SIMD[DType.int8, 2] = SIMD[DType.int8, 2](0, 0)\nb[0] = 200\n");
    assert_eq!(lane(&binding(&e, "b"), 0), -56);
}

#[test]
fn simd_lane_write_through_a_struct_field() {
    let e = run(
        "@fieldwise_init\nstruct V:\n    var data: SIMD[DType.int32, 4]\n\nvar s: V = V(SIMD[DType.int32, 4](5, 6, 7, 8))\ns.data[3] = 99\n",
    );
    let data = match binding(&e, "s") {
        PayloadValue::Struct { fields, .. } => fields[0].value.clone(),
        _ => panic!(),
    };
    assert_eq!(lane(&data, 3), 99);
}

#[test]
fn simd_lane_write_out_of_range_is_a_runtime_error() {
    let err = run_err("var v: SIMD[DType.int32, 2] = SIMD[DType.int32, 2](1, 2)\nv[5] = 0\n");
    assert!(matches!(err, RuntimeError::TypeError(_)), "got {err:?}");
}

// --- Float64 / SIMD unification ---

#[test]
fn width1_float64_simd_is_a_native_float64() {
    // Constructing SIMD[DType.float64, 1] yields a `Float64`, one lane.
    let e =
        run("var a: SIMD[DType.float64, 1] = SIMD[DType.float64, 1](3.5)\nvar b: Float64 = a\n");
    assert_eq!(binding(&e, "a"), float(3.5));
    assert_eq!(binding(&e, "b"), float(3.5));
}

#[test]
fn float64_vector_arithmetic_and_lane_read() {
    let e = run(
        "var v: SIMD[DType.float64, 4] = SIMD[DType.float64, 4](1.0, 2.0, 3.0, 4.0)\nvar d: SIMD[DType.float64, 4] = v + v\nvar lane: Float64 = d[3]\n",
    );
    assert_eq!(binding(&e, "lane"), float(8.0)); // (4+4)
}

#[test]
fn float64_lane_write_and_aug_and_splat() {
    let e = run(
        "var a: Float64 = 100.0\nvar v: SIMD[DType.float64, 4] = SIMD[DType.float64, 4](1.0, 2.0, 3.0, 4.0)\nv[0] = a\nv[1] += 10.0\nvar lane0: Float64 = v[0]\nvar lane1: Float64 = v[1]\n",
    );
    assert_eq!(binding(&e, "lane0"), float(100.0));
    assert_eq!(binding(&e, "lane1"), float(12.0));
}

#[test]
fn float64_keeps_full_precision_unlike_float32() {
    // float64 does NOT round to single precision; float32 does.
    let e = run(
        "var a: Float64 = 0.1\nvar big: SIMD[DType.float64, 1] = SIMD[DType.float64, 1](0.1)\nvar eq: Bool = big == a\n",
    );
    assert_eq!(binding(&e, "eq"), boolean(true));
    let f32 = run("var s: SIMD[DType.float32, 1] = SIMD[DType.float32, 1](0.1)\n");
    // The float32 lane is rounded, so it differs from the exact f64 0.1.
    assert_ne!(
        binding(&f32, "s"),
        PayloadValue::Simd {
            dtype: PayloadDtype(mojito::Dtype::Float32),
            lanes: vec![PayloadLane::Float(0.1f64.to_bits())]
        }
    );
}

// --- Walrus ---

#[test]
fn walrus_updates_and_produces_its_value() {
    assert_eq!(
        output("def main():\n    var n: Int = 0\n    var y: Int = (n := 5)\n    print(y, n)\n"),
        "5 5\n"
    );
}

/// A register-passable walrus is the value it stored, which a later operand
/// changing its target does not change; a memory one is its destination,
/// read at the call's setup.
#[test]
fn walrus_operand_is_stored_where_it_is_written() {
    assert_eq!(
        output(include_str!("../assets/ok/walrus_operand_order.mojo")),
        concat!(
            "two 5 105\n",
            "two 205 205\n",
            "owned 5 105\n",
            "owned 205 205\n",
            "two 4 104\n",
            "two 204 204\n",
            "two 9 109\n",
            "two 209 209\n",
            "106\n",
            "406\n",
            "lend 104 104\n",
            "copy 105\n",
            "own 105 105\n",
            "own 205 205\n",
            "field 106 106\n",
            "214\n",
            "1\n",
            "2\n",
        )
    );
}

/// A borrowing conversion's result is used in the slot it was built in, so
/// neither its copy nor its move initializer runs, and a temporary's field
/// is lent to the call or the conversion that reads it.
#[test]
fn conversion_result_is_used_in_its_slot() {
    assert_eq!(
        output(include_str!(
            "../assets/ok/conversion_result_used_in_its_slot.mojo"
        )),
        concat!(
            "view n v\n",
            "drop view n\n",
            "owned n v\n",
            "drop view n\n",
            "view x! v\n",
            "drop view x!\n",
            "owned y! v\n",
            "drop view y!\n",
            "loud a\n",
            "drop loud a\n",
            "drop loud b\n",
            "drop loud a\n",
            "drop loud b\n",
            "named b\n",
        )
    );
}

/// An operator's result that borrows an operand keeps it alive as its
/// dunder's method call does.
#[test]
fn operator_result_keeps_its_operand_alive() {
    assert_eq!(
        output(include_str!(
            "../assets/ok/operator_result_borrows_operand.mojo"
        )),
        concat!(
            "plain\n",
            "del 1\n",
            "2\n",
            "reflected\n",
            "del 2\n",
            "12\n",
            "prefix\n",
            "del 3\n",
            "2\n",
            "views\n",
            "del 4\n",
            "-8\n",
            "take\n",
            "del 5\n",
            "6\n",
            "take\n",
            "del 6\n",
            "16\n",
            "take\n",
            "del 7\n",
            "6\n",
            "bound\n",
            "del 8\n",
            "10\n",
            "element\n",
            "del 9\n",
            "19\n",
            "1\n",
            "2\n",
            "3\n",
            "del cells\n",
        )
    );
}

#[test]
fn unsafe_pointer_provenance_arithmetic_and_deallocation() {
    assert_eq!(
        output(
            "from std.memory.alloc import unsafe_alloc\n\ndef main():\n    var base = unsafe_alloc[Int](3, alignment=16)\n    base[1] = 42\n    var next = base + 1\n    print(next[0], next - base, next == base + 1)\n    base.unsafe_free()\n"
        ),
        "42 1 True\n"
    );
    assert!(run_err("from std.memory.alloc import unsafe_alloc\n\ndef main():\n    var p = unsafe_alloc[Int](1)\n    var q = p\n    p.unsafe_free()\n    print(q[0])\n").to_string().contains("use after"));
}

// --- Inferred `var` ---

#[test]
fn inferred_var_takes_the_values_natural_type() {
    let e = run("var i = 5\nvar f = 3.5\nvar s = \"hi\"\nvar b = True\nvar g = 1 + 2\n");
    assert_eq!(binding(&e, "i"), PayloadValue::Int(5));
    assert_eq!(binding(&e, "f"), float(3.5));
    // An un-annotated string binding materializes the nominal String.
    assert_nominal(&binding(&e, "s"), "String");
    assert_eq!(binding(&e, "b"), boolean(true));
    assert_eq!(binding(&e, "g"), PayloadValue::Int(3));
}

#[test]
fn inferred_var_list_is_mutable_and_reassignable() {
    let e = run(
        "var xs: List[Int] = [1, 2]\nxs.append(3)\nvar total = 0\nfor x in xs:\n    total += x\n",
    );
    assert_nominal(&binding(&e, "xs"), "List");
    assert_eq!(binding(&e, "total"), PayloadValue::Int(6));
}

// --- Tuples ---

#[test]
fn tuple_construction_indexing_and_value_semantics() {
    let e = run_compiled(
        "var t: Tuple[Int, Float64, String] = (1, 2.5, \"hi\")\nvar a: Int = t[0]\nvar b: Float64 = t[1]\nvar c: String = t[2]\n",
    );
    assert_eq!(binding(&e, "a"), PayloadValue::Int(1));
    assert_eq!(binding(&e, "b"), float(2.5));
    assert_nominal(&binding(&e, "c"), "String");
    assert_nominal(&binding(&e, "t"), "Tuple");
}

#[test]
fn consuming_list_extend_self_overload_runs() {
    // `List.extend`'s consuming overload takes `var other: Self` beside a
    // borrowing `extend(elements: Span[Self.T])`. The `$ov$Self` key must agree
    // between the declaration and the call site for the specialized `List[Int]`,
    // or the VM raises "unknown method". A generic struct exercising a self-typed
    // same-arity overload end-to-end (raw user generics with a `T`-typed field
    // cannot run in the lower test seams).
    let e = run_compiled(
        "from std.collections.list import List\n\
         var a: List[Int] = [1, 2, 3]\n\
         var b: List[Int] = [4, 5]\n\
         a.extend(b^)\n\
         var count: Int = len(a)\n\
         var total = 0\n\
         for x in a:\n\
         \x20   total += x\n",
    );
    assert_eq!(binding(&e, "count"), PayloadValue::Int(5));
    assert_eq!(binding(&e, "total"), PayloadValue::Int(15));
}

#[test]
fn list_operators_route_consuming_calls_through_the_extend_overload() {
    let e = run_compiled(
        "from std.collections.list import List\n\
         var left: List[Int] = [1, 2]\n\
         var right: List[Int] = [3, 4]\n\
         var combined = left + right^\n\
         var extra: List[Int] = [5, 6]\n\
         left += extra^\n\
         var repeated = left * 2\n\
         var combined_len = len(combined)\n\
         var combined_last = combined[3]\n\
         var left_len = len(left)\n\
         var left_last = left[3]\n\
         var repeated_len = len(repeated)\n\
         var repeated_last = repeated[7]\n",
    );
    assert_eq!(binding(&e, "combined_len"), PayloadValue::Int(4));
    assert_eq!(binding(&e, "combined_last"), PayloadValue::Int(4));
    assert_eq!(binding(&e, "left_len"), PayloadValue::Int(4));
    assert_eq!(binding(&e, "left_last"), PayloadValue::Int(6));
    assert_eq!(binding(&e, "repeated_len"), PayloadValue::Int(8));
    assert_eq!(binding(&e, "repeated_last"), PayloadValue::Int(6));
}

#[test]
fn tuple_element_coercion_at_runtime() {
    // `(1, 2)` into `Tuple[Float64, Float64]` materializes each element to Float64.
    let e = run_compiled("var t: Tuple[Float64, Float64] = (1, 2)\n");
    // A nominal `Tuple` freezes as its elements.
    assert_eq!(
        binding(&e, "t"),
        PayloadValue::Tuple(vec![float(1.0), float(2.0)])
    );
}

#[test]
fn intrinsic_tuple_results_cross_the_nominal_boundary() {
    let e = run_compiled(
        "var quotient_and_remainder = divmod(7, 2)\nvar normalized = Slice(None, None, -1).indices(4)\n",
    );
    assert_nominal(&binding(&e, "quotient_and_remainder"), "Tuple");
    assert_nominal(&binding(&e, "normalized"), "Tuple");
}

#[test]
fn function_returns_a_tuple() {
    let e = run_compiled(
        "def stats() -> Tuple[Int, Int]:\n    return (512, 4)\n\nvar s = stats()\nvar points: Int = s[0]\nvar scans: Int = s[1]\n",
    );
    assert_nominal(&binding(&e, "s"), "Tuple");
    assert_eq!(binding(&e, "points"), PayloadValue::Int(512));
    assert_eq!(binding(&e, "scans"), PayloadValue::Int(4));
}

#[test]
fn default_argument_values_fill_missing_trailing_args() {
    // Omitted trailing arg uses the default; provided arg overrides it.
    let e = output(
        "def p(b: Int, e: Int = 2) -> Int:\n    return b ** e\n\ndef main():\n    print(p(3))\n    print(p(3, 3))\n",
    );
    assert_eq!(e, "9\n27\n");
}

#[test]
fn evaluated_default_arguments_fill_missing_args() {
    // A default that is no literal (a construction, arithmetic over a module
    // constant) runs as code for each call that leaves its slot out, so an
    // owned default is fresh at every such call.
    let e = output(concat!(
        "comptime TWO = 2

",
        "def f(s: String = String(\"a\") + String(\"b\"), x: Int = TWO + 1) -> String:\n",
        "    return s + String(x)\n\n",
        "def grow(var xs: List[Int] = List[Int]()) -> Int:\n",
        "    xs.append(1)\n",
        "    return len(xs)\n\n",
        "struct S:\n",
        "    def __init__(out self):\n",
        "        pass\n\n",
        "    def label(self, s: String = String(\"m\")) -> String:\n",
        "        return s\n\n",
        "def main():\n",
        "    def inner(s: String = String(\"in\")) -> String:\n",
        "        return s\n\n",
        "    print(f(), f(\"c\"), f(x=4))\n",
        "    print(grow(), grow())\n",
        "    print(S().label(), inner())\n",
    ));
    assert_eq!(e, "ab3 c3 ab4\n1 1\nm in\n");
}

#[test]
fn main_is_called_as_entry_point() {
    let e = output("def main():\n    print(\"hi\")\n");
    assert_eq!(e, "hi\n");
}

#[test]
fn keyword_arguments_bind_by_name() {
    // Keyword args match by name regardless of order; mix with positional + default.
    let e = output(
        "def sub(a: Int, b: Int, c: Int = 100) -> Int:\n    return a - b + c\n\ndef main():\n    print(sub(10, 3))\n    print(sub(b=3, a=10))\n    print(sub(10, c=0, b=3))\n",
    );
    assert_eq!(e, "107\n107\n7\n");
}

#[test]
fn variadic_args_collects_extra_positional_args() {
    let e = output(
        "def sum(*values: Int) -> Int:\n    var t: Int = 0\n    for v in values:\n        t = t + v\n    return t\n\ndef main():\n    print(sum())\n    print(sum(1, 2, 3))\n    print(sum(10, 20, 30, 40))\n",
    );
    assert_eq!(e, "0\n6\n100\n");
}

#[test]
fn heterogeneous_variadic_pack_preserves_all_runtime_values() {
    assert_eq!(
        output(
            "def count[*ArgTypes: AnyType](*args: *ArgTypes) -> Int:\n    return len(args)\n\ndef main():\n    print(count(1, \"two\", True))\n"
        ),
        "3\n"
    );
}

#[test]
fn variadic_args_after_regular_params() {
    let e = output(
        "def tag(label: StringLiteral, *nums: Int) -> Int:\n    return len(nums)\n\ndef main():\n    print(tag(\"a\"))\n    print(tag(\"a\", 1, 2, 3))\n",
    );
    assert_eq!(e, "0\n3\n");
}

#[test]
fn mut_param_writes_back_to_caller() {
    // A `mut` reference parameter mutates the caller's variable.
    let ev = output(
        "def incr(mut x: Int):\n    x = x + 1\n\ndef main():\n    var n: Int = 5\n    incr(n)\n    print(n)\n",
    );
    assert_eq!(ev, "6\n");
}

#[test]
fn mut_param_mutates_a_struct_field() {
    let ev = output(
        "@fieldwise_init\nstruct Counter:\n    var n: Int\n\ndef bump(mut c: Counter, k: Int):\n    c.n = c.n + k\n\ndef main():\n    var c: Counter = Counter(0)\n    bump(c, 5)\n    bump(c, 3)\n    print(c.n)\n",
    );
    assert_eq!(ev, "8\n");
}

#[test]
fn ref_param_also_writes_back() {
    // An explicitly mutable `ref` uses the reference-handle write-back path.
    let ev = output(
        "def set_to[origin: Origin[mut=True]](ref[origin] x: Int, v: Int):\n    x = v\n\ndef main():\n    var n: Int = 0\n    set_to(n, 42)\n    print(n)\n",
    );
    assert_eq!(ev, "42\n");
}

#[test]
fn maybe_uninit_leak_semantics() {
    // The exact destructor trace: unsafe_deinit runs the payload destructor;
    // unsafe_forget and an overwriting unsafe_write leak (never running it);
    // a taken payload drops normally after the `print` that reads it. A
    // plain `_ = b^` discard of the linear wrapper is a checker error
    // (upstream's rule).
    let ev = output(
        "from std.memory import MaybeUninit\n\nstruct Recorder(Movable, Deinitable):\n    var id: Int\n    def __init__(out self, id: Int):\n        self.id = id\n    def __deinit__(deinit self):\n        print(\"deinit\", self.id)\n\ndef main():\n    var a = MaybeUninit[Recorder](Recorder(1))\n    a^.unsafe_deinit()\n    var c = MaybeUninit[Recorder](Recorder(3))\n    c^.unsafe_forget()\n    var d = MaybeUninit[Recorder]()\n    d.unsafe_write(Recorder(4))\n    d.unsafe_write(Recorder(5))\n    var got = d^.unsafe_assume_init()\n    print(\"got\", got.id)\n",
    );
    assert_eq!(ev, "deinit 1\ngot 5\ndeinit 5\n");
}

#[test]
fn maybe_uninit_receiver_overloads_in_one_program() {
    // The deinit/ref unsafe_assume_init pair resolves by receiver transfer
    // and both lower to distinct convention-qualified symbols.
    let ev = output(
        "from std.memory import MaybeUninit\n\ndef main():\n    var a = MaybeUninit[Int](7)\n    print(a.unsafe_assume_init())\n    print(a^.unsafe_assume_init())\n",
    );
    assert_eq!(ev, "7\n7\n");
}

/// A member's result or field spelled over the receiver's origin
/// (`-> Self`, `Span.IteratorType[origin_of(self)]`, a field `Span[Int,
/// Self.o]`) takes the receiver's decided `mut`, as upstream infers it from
/// the substituted origin: with the pre-elaboration pipeline off, indexing
/// and iterating a sliced `Span` and a struct's `Span` field run the
/// `Span[True, Int]` instance their values are, not an erased one.
#[test]
fn origin_derived_mutability_follows_the_receiver_without_pre_elaboration() {
    let source = "struct W[m: Bool, //, o: Origin[mut=m]](Copyable):\n    var s: Span[Int, Self.o]\n\n    def __init__(out self, s: Span[Int, Self.o]):\n        self.s = s\n\ndef main():\n    var xs = List[Int]()\n    xs.append(1)\n    xs.append(2)\n    xs.append(3)\n    var sp = Span(xs)\n    var sub = sp[1:3]\n    print(sub[0])\n    var subtotal = 0\n    for x in sub:\n        subtotal += x\n    print(subtotal)\n    for ref x in sp:\n        x += 10\n    var w = W(Span(xs))\n    print(w.s[0])\n";
    let compiler = Compiler::default().with_pre_elaboration(false);
    let program = compiler
        .compile_source(source, Path::new("evaluator_test.mojo"))
        .expect("compile error");
    let execution = compiler.execute(&program).expect("runtime error");
    assert_eq!(execution.output, "2\n5\n11\n");
}

/// A raise an inlined body places from its call's error region inside its
/// scope leaves that scope by a flag when the caller is inlined in turn
/// at a call that breaks its own scope with one, at `-O0` as at the
/// default level: `find` returns from inside a loop, so its scope stays a
/// loop inside `outer`, and `run`'s call of `outer` carries its flag.
#[test]
fn a_placed_raise_leaves_each_nested_inlined_scope() {
    let source = "@inline(.always)\ndef find(s: StringSpan, k: Int) raises -> String:\n    if k < 0:\n        raise Error(\"neg\")\n    var index = 0\n    var seen = 0\n    while index < 10:\n        var end = index + 2\n        if seen == k:\n            return String(s)\n        seen += 1\n        index = end\n    raise Error(\"out of range\")\n\n@inline(.always)\ndef outer(s: String, k: Int) raises -> String:\n    return find(StringSpan(s), k)\n\ndef run(k: Int) raises:\n    print(outer(\"ab\", k))\n\ndef main():\n    try:\n        run(1)\n        run(7)\n    except e:\n        print(\"caught\", e)\n    try:\n        run(-1)\n    except e:\n        print(\"caught\", e)\n";
    for compiler in [
        Compiler::default(),
        Compiler::default().with_pre_elaboration(false),
    ] {
        let program = compiler
            .compile_source(source, Path::new("evaluator_test.mojo"))
            .expect("compile error");
        let execution = compiler.execute(&program).expect("runtime error");
        assert_eq!(execution.output, "ab\ncaught out of range\ncaught neg\n");
    }
}

#[test]
fn copy_construction_of_a_reference_result_binding_copies_its_referent() {
    // `T(copy=h)`, with `h` a `ref` binding of a call's reference result,
    // copies the referent the binding's handle reaches, by address for a
    // memory-only `T` and by value for a register-passable one.
    assert_eq!(
        output(
            "@fieldwise_init\nstruct P(Copyable):\n    var s: String\n\n\
             def p_of(ref p: P) -> ref[p] P:\n    return p\n\n\
             def int_of(ref p: P, ref n: Int) -> ref[n] Int:\n    return n\n\n\
             def main():\n    var p = P(String(\"z\"))\n    var n = 7\n\
             \x20   ref h = p_of(p)\n    var c = P(copy=h)\n\
             \x20   ref i = int_of(p, n)\n    var d = Int(copy=i)\n    print(c.s, d)\n"
        ),
        "z 7\n"
    );
}
