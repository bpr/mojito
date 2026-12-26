//! Phase 4 — ASAP destruction (`__deinit__`) tests.
//!
//! The compiler elaborates drops (`check_lifetimes::check_and_elaborate`, on the
//! dialects) before executing, placing a death at each variable's last use. A struct's `__deinit__` runs
//! there — *at last use*, not at scope end — and a value's struct fields are
//! destroyed in reverse declaration order. The private heterogeneous pack
//! storage behind nominal `Tuple` follows Mojo's distinct left-to-right element
//! order. These behaviors are asserted directly on VM output.
//!
//! `__deinit__` uses Mojo's `def __deinit__(deinit self)` signature. The checker
//! validates that lifecycle contract; the VM invokes the selected destructor.

use mojito::Compiler;
use std::path::Path;

fn vm(src: &str) -> String {
    let compiler = Compiler::default().with_snippet_module_scope();
    let program = compiler
        .compile_source(src, Path::new("drops_test.mojo"))
        .expect("compile error");
    compiler.execute(&program).expect("vm run failed").output
}

fn compile_error(src: &str) -> String {
    let compiler = Compiler::default().with_snippet_module_scope();
    compiler
        .compile_source(src, Path::new("drops_test.mojo"))
        .expect_err("expected compilation to fail")
        .to_string()
}

const RES: &str = "@fieldwise_init\nstruct Res:\n    var id: Int\n    def __deinit__(deinit self):\n        print(\"del\", self.id)\n\n";

const MOVABLE_NOISY: &str = "struct Noisy(Movable):\n    var id: Int\n\n    def __init__(out self, id: Int):\n        self.id = id\n\n    def __init__(out self, *, deinit move: Self):\n        self.id = move.id\n\n    def __deinit__(deinit self):\n        print(\"drop\", self.id)\n\n";

#[test]
fn del_runs_at_last_use_not_scope_end() {
    // `a`'s last use is `a.id`; ASAP destruction runs `__deinit__` there — *before*
    // the following statement (scope-end semantics would print "del 1" last).
    let src = format!(
        "{RES}def main():\n    var a: Res = Res(1)\n    var n: Int = a.id\n    print(\"after a\")\n    print(n)\n"
    );
    assert_eq!(vm(&src), "del 1\nafter a\n1\n");
}

#[test]
fn a_conditional_type_argument_moved_as_its_arm_is_not_destroyed() {
    // `arg^` under `comptime if c` moves the whole argument through a
    // rebind to the arm's type: the callee destroys it once, after its
    // body, and the caller destroys nothing, as the pin prints.
    let src = format!(
        "{RES}@fieldwise_init\nstruct Other:\n    var id: Int\n    def __deinit__(deinit self):\n        print(\"del other\", self.id)\n\ndef take(var r: Res):\n    print(\"took\", r.id)\n\ndef eliminate[c: Bool](var arg: Res if c else Other):\n    comptime if c:\n        take(arg^)\n\ndef main():\n    eliminate[True](Res(1))\n    eliminate[False](Other(2))\n"
    );
    assert_eq!(vm(&src), "took 1\ndel 1\ndel other 2\n");
}

#[test]
fn struct_operator_operand_owner_dies_before_the_result_consumer() {
    // `r + 1` is `r.__add__(1)`: the operands' owners die when the dunder
    // returns, before `print` consumes its result, as the pin orders them.
    let src = "struct S(Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __add__(self, o: Int) -> Int:\n        return self.v + o\n    def __sub__(self, o: Self) -> Int:\n        return self.v - o.v\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n\ndef main():\n    var r = S(1)\n    print(r + 1)\n    var b = S(2)\n    var c = S(3)\n    print(b - c)\n";
    assert_eq!(vm(src), "del 1\n2\ndel 3\ndel 2\n-1\n");
}

#[test]
fn discarded_non_raising_call_result_dies_before_its_temporaries() {
    // A non-raising call writes its result in place, so a discarded result
    // dies at the call, ahead of the call's argument temporaries and the
    // owners it last uses; a raising call's result is taken after them.
    let src = "struct S(Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __add__(self, o: S) -> S:\n        return S(self.v + o.v)\n    def __radd__(self, o: Int) -> S:\n        return S(self.v + o)\n    def __del__(deinit self):\n        print(\"del\", self.v)\n\ndef mk(a: S, b: S) -> S:\n    return S(a.v * b.v)\n\ndef mkr(a: S) raises -> S:\n    return S(a.v * 10)\n\ndef main() raises:\n    S(7).__add__(S(8))\n    S(1) + S(2)\n    1 + S(18)\n    var a = S(2)\n    mk(a, S(3))\n    mkr(S(4))\n";
    assert_eq!(
        vm(src),
        "del 15\ndel 8\ndel 7\ndel 3\ndel 2\ndel 1\ndel 19\ndel 18\ndel 6\ndel 3\ndel 2\ndel 4\ndel 40\n"
    );
}

#[test]
fn dead_declaration_of_a_call_result_dies_before_its_temporaries() {
    // `var k = mk(...)` initializes `k` in place, so an unused `k` dies at
    // the call, before its arguments; `_ =` is a separate store after them.
    let src = "struct S(Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __del__(deinit self):\n        print(\"del\", self.v)\n\ndef mk(a: S, b: S) -> S:\n    return S(a.v * b.v)\n\ndef main():\n    var g = S(11)\n    var k = mk(g, S(3))\n    var d = S(8)\n    _ = mk(d, S(9))\n";
    assert_eq!(vm(src), "del 33\ndel 3\ndel 11\ndel 9\ndel 8\ndel 72\n");
}

#[test]
fn constructor_read_temporaries_die_when_the_initializer_returns() {
    // A construction is its `__init__`'s call: the caller destroys its read
    // temporaries once the initializer returns, after an unused `var` result
    // written in place and before a `_ =` store, as the pin orders them.
    let src = "@fieldwise_init\nstruct S(Copyable, Movable):\n    var v: Int\n    def __init__(out self, *, copy: Self):\n        self.v = copy.v + 100\n        print(\"copy\", copy.v)\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n\nstruct P(Movable):\n    var t: Int\n    def __init__(out self, x: S, y: S):\n        self.t = x.v + y.v\n    def __deinit__(deinit self):\n        print(\"delP\", self.t)\n\nstruct V(Movable):\n    var n: Int\n    def __init__(out self, *xs: S):\n        self.n = len(xs)\n    def __deinit__(deinit self):\n        print(\"delV\", self.n)\n\ndef take(p: P):\n    print(\"take\", p.t)\n\ndef main():\n    print(P(S(1), S(2)).t)\n    var p = P(S(3), S(4))\n    _ = P(S(5), S(6))\n    var z = P(y=S(9), x=S(10))\n    take(P(S(11), S(12)))\n    var v = V(S(18), S(19))\n";
    assert_eq!(
        vm(src),
        "del 2\ndel 1\n3\ndelP 3\ndelP 7\ndel 4\ndel 3\ndel 6\ndel 5\ndelP 11\ndelP 19\ndel 10\ndel 9\ndel 12\ndel 11\ntake 23\ndelP 23\ndelV 2\ndel 19\ndel 18\n"
    );
}

#[test]
fn constructor_reads_a_place_argument_without_copying() {
    // `P(s, s)` borrows `s` at both read parameters, as the pin does: no
    // copy runs, so none leaks.
    let src = "@fieldwise_init\nstruct S(Copyable, Movable):\n    var v: Int\n    def __init__(out self, *, copy: Self):\n        self.v = copy.v + 100\n        print(\"copy\", copy.v)\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n\nstruct P(Movable):\n    var t: Int\n    def __init__(out self, x: S, y: S):\n        self.t = x.v + y.v\n    def __deinit__(deinit self):\n        print(\"delP\", self.t)\n\ndef main():\n    var s = S(13)\n    var q = P(s, s)\n";
    assert_eq!(vm(src), "delP 26\ndel 13\n");
}

#[test]
fn raising_constructor_result_is_taken_after_its_temporaries() {
    // A raising `__init__` makes its construction a raising call, whose
    // result is bound after its argument temporaries die.
    let src = "@fieldwise_init\nstruct S(Copyable, Movable):\n    var v: Int\n    def __init__(out self, *, copy: Self):\n        self.v = copy.v + 100\n        print(\"copy\", copy.v)\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n\nstruct P(Movable):\n    var t: Int\n    def __init__(out self, x: S, y: S, z: Int) raises:\n        self.t = x.v + y.v + z\n    def __deinit__(deinit self):\n        print(\"delP\", self.t)\n\ndef main() raises:\n    var r = P(S(20), S(21), 1)\n";
    assert_eq!(vm(src), "del 21\ndel 20\ndelP 42\n");
}

#[test]
fn raising_constructor_outside_a_raising_context_is_rejected() {
    let src = "@fieldwise_init\nstruct S(Copyable, Movable):\n    var v: Int\n    def __init__(out self, *, copy: Self):\n        self.v = copy.v + 100\n        print(\"copy\", copy.v)\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n\nstruct P(Movable):\n    var t: Int\n    def __init__(out self, x: S, y: S, z: Int) raises:\n        self.t = x.v + y.v + z\n    def __deinit__(deinit self):\n        print(\"delP\", self.t)\n\ndef f():\n    var r = P(S(1), S(2), 1)\n\ndef main():\n    f()\n";
    assert!(compile_error(src).contains("requires a surrounding 'try' block"));
}

const REF_V: &str = "@fieldwise_init\nstruct R(TrivialRegisterPassable):\n    var n: Int\n    def show(self):\n        print(\"R.show\", self.n)\n\nstruct V(Movable):\n    var x: Int\n    var r: R\n    def __init__(out self, x: Int):\n        self.x = x\n        self.r = R(x)\n    def __deinit__(deinit self):\n        print(\"del V\", self.x)\n    def __getitem__(ref self, i: Int) -> ref[self.x] Int:\n        return self.x\n    def getr(ref self) -> ref[self.r] R:\n        return self.r\n    def name(self) -> String:\n        return String(\"s\") + String(self.x)\n\ndef mk(x: Int) -> V:\n    return V(x)\n\ndef show(n: Int):\n    print(\"show\", n)\n\ndef show2(a: Int, b: Int):\n    print(\"show2\", a, b)\n\n";

#[test]
fn reference_read_owner_dies_at_call_setup() {
    // A register-passable read through a reference holds its own bits: the
    // owner the reference borrows (a temporary, a named local, or the target
    // of a `ref` binding) dies at setup of the call loading it, in parameter
    // order, as the pin orders them.
    let src = format!(
        "{REF_V}def main():\n    show(mk(1)[0])\n    var v = mk(2)\n    show(v[0])\n    var w = mk(3)\n    ref r = w[0]\n    show(r)\n    show2(mk(4)[0], mk(5)[0])\n"
    );
    assert_eq!(
        vm(&src),
        "del V 1\nshow 1\ndel V 2\nshow 2\ndel V 3\nshow 3\ndel V 4\ndel V 5\nshow2 4 5\n"
    );
}

#[test]
fn reference_result_field_owner_dies_at_call_setup() {
    // A field read out of a reference result, and a register-passable `read
    // self` receiver read through one, load at call setup the same way.
    let src = format!("{REF_V}def main():\n    show(mk(1).getr().n)\n    mk(2).getr().show()\n");
    assert_eq!(vm(&src), "del V 1\nshow 1\ndel V 2\nR.show 2\n");
}

#[test]
fn reference_read_owner_outlives_an_addressed_consumer() {
    // `print` takes its pack by address and a memory-only `String` is passed
    // by address, so the owner outlives the call; a register-passable value
    // whose type names an origin keeps that origin's storage live through
    // the callee dereferencing it.
    let src = format!(
        "{REF_V}@fieldwise_init\nstruct H[o: Origin](TrivialRegisterPassable):\n    var p: Pointer[Int, Self.o]\n\nstruct Box[o: Origin](Movable):\n    var h: H[Self.o]\n    def __init__(out self, h: H[Self.o]):\n        self.h = h\n    def get(ref self) -> ref[self.h] H[Self.o]:\n        return self.h\n\ndef shows(s: String):\n    print(\"shows\", s)\n\ndef use(h: H):\n    print(\"use\", h.p[])\n\ndef main():\n    print(mk(1)[0])\n    shows(mk(2).name())\n    var v = V(3)\n    var b = Box(H(Pointer(to=v.x)))\n    use(b.get())\n    print(\"end\")\n"
    );
    assert_eq!(
        vm(&src),
        "1\ndel V 1\ndel V 2\nshows s2\nuse 3\ndel V 3\nend\n"
    );
}

#[test]
fn register_borrow_owners_die_in_argument_order() {
    // The call uses each register borrow's source once it returns, in
    // argument order, so the owners die in that order, as at the pin.
    let src = "@fieldwise_init\nstruct Value(RegisterPassable):\n    var id: Int\n\nstruct Owner:\n    var value: Value\n\n    def __init__(out self, id: Int):\n        self.value = Value(id)\n\n    def __deinit__(deinit self):\n        print(\"del\", self.value.id)\n\ndef sum(a: Value, b: Value) -> Int:\n    print(\"sum\")\n    return a.id + b.id\n\ndef main():\n    var a = Owner(1)\n    var b = Owner(2)\n    print(sum(a.value, b.value))\n    var c = Owner(3)\n    var d = Owner(4)\n    print(sum(d.value, c.value))\n";
    assert_eq!(vm(src), "sum\ndel 1\ndel 2\n3\nsum\ndel 4\ndel 3\n7\n");
}

#[test]
fn trait_bound_call_loads_by_value_argument_before_the_call() {
    // `s.sh(b.t)` through the bound passes `b.t` by the requirement's `read`
    // `Int` parameter, so `b` dies at call setup, as the pin orders it; the
    // `mut` requirement `s.bump(c.t)` keeps `c` through the call.
    let src = "trait Sh:\n    def sh(self, x: Int) -> Int: ...\n    def bump(self, mut x: Int) -> Int: ...\n\nstruct S(Sh, Copyable, Movable):\n    def __init__(out self):\n        pass\n    def sh(self, x: Int) -> Int:\n        print(\"sh\")\n        return x\n    def bump(self, mut x: Int) -> Int:\n        print(\"bump\")\n        return x\n\n@fieldwise_init\nstruct W(Movable):\n    var t: Int\n    def __deinit__(deinit self):\n        print(\"del\", self.t)\n\ndef run[T: Sh](s: T):\n    var b = W(1)\n    print(s.sh(b.t))\n    var c = W(2)\n    print(s.bump(c.t))\n\ndef main():\n    run(S())\n";
    assert_eq!(vm(src), "del 1\nsh\n1\nbump\ndel 2\n2\n");
}

#[test]
fn trait_bound_comparison_destroys_operand_before_consumer() {
    // `x < a` through the `Comparable` bound is `__lt__`'s call, so the copy
    // `x` dies when it returns, before `print` runs, as the pin orders it.
    let src = "struct S(Comparable, Copyable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __init__(out self, *, copy: Self):\n        self.v = copy.v\n    def __lt__(self, other: Self) -> Bool:\n        return self.v < other.v\n    def __eq__(self, other: Self) -> Bool:\n        return self.v == other.v\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n\ndef f[T: Comparable & Copyable & Deinitable](a: T):\n    var x = a.copy()\n    print(x < a)\n\ndef main():\n    f(S(9))\n";
    assert_eq!(vm(src), "del 9\nFalse\ndel 9\n");
}

#[test]
fn chained_comparison_link_owners_die_at_their_link() {
    // Each link of `a < b < c` is `__lt__`'s call: `a` dies after the first
    // link, the middle's copy and `c` after the second, as the pin orders
    // them.
    let src = "struct S(ImplicitlyCopyable, Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __lt__(self, o: Self) -> Bool:\n        return self.v < o.v\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n\ndef main():\n    var a = S(1)\n    var b = S(2)\n    var c = S(3)\n    print(a < b < c)\n";
    assert_eq!(vm(src), "del 1\ndel 2\ndel 2\ndel 3\nTrue\n");
}

#[test]
fn struct_operator_temporary_operands_die_when_the_dunder_returns() {
    // `S(1) < S(2)` is `__lt__`'s call: the caller destroys both temporary
    // operands once it returns, the argument before the receiver, as the
    // pin does; a chain's ends die at their links, its middle at the chain.
    let src = "struct S(Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __lt__(self, o: Self) -> Bool:\n        return self.v < o.v\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n\ndef main():\n    print(S(1) < S(2))\n    print(S(5) < S(6) < S(7))\n";
    assert_eq!(vm(src), "del 2\ndel 1\nTrue\ndel 5\ndel 7\ndel 6\nTrue\n");
}

#[test]
fn struct_operator_reads_a_subscript_operand_in_place() {
    // `xs[0] < xs[1]` reads each element through `__getitem__`'s reference,
    // as the pin does: no copy, so nothing to leak. Only a chain's first
    // middle is copied, into the temporary its second link reads.
    let src = "struct S(ImplicitlyCopyable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __init__(out self, *, copy: Self):\n        self.v = copy.v\n        print(\"copy\", self.v)\n    def __lt__(self, o: Self) -> Bool:\n        return self.v < o.v\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n\ndef main():\n    var xs = [S(1), S(2), S(3)]\n    print(xs[0] < xs[1])\n    print(xs[0] < xs[1] < xs[2])\n";
    assert_eq!(vm(src), "True\ncopy 2\ndel 2\ndel 1\ndel 2\ndel 3\nTrue\n");
}

#[test]
fn by_value_subscript_result_dies_after_its_call() {
    // A by-value `__getitem__` result is its call's owned temporary, so a
    // read argument and an operator operand destroy it once the call
    // returns, as the pin does.
    let src = "struct S(Copyable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __lt__(self, o: Self) -> Bool:\n        return self.v < o.v\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n\nstruct B:\n    def __init__(out self):\n        pass\n    def __getitem__(self, i: Int) -> S:\n        return S(i)\n\ndef f(s: S):\n    print(\"f\", s.v)\n\ndef main():\n    var b = B()\n    f(b[1])\n    print(b[2] < b[3])\n";
    assert_eq!(vm(src), "f 1\ndel 1\ndel 3\ndel 2\nTrue\n");
}

#[test]
fn mut_self_reassignment_destroys_the_replaced_value() {
    // `self = Holder(2)` writes through the receiver's own handle into the
    // caller's storage: the write defines the receiver in drop liveness, so
    // the old value dies at its last use before it.
    let src = "@fieldwise_init\nstruct Inner(Movable):\n    var id: Int\n    def __deinit__(deinit self):\n        print(\"del\", self.id)\n\nstruct Holder(Movable):\n    var item: Inner\n\n    def __init__(out self, id: Int):\n        self.item = Inner(id)\n\n    def reset(mut self, id: Int):\n        self = Holder(id)\n\ndef main():\n    var h = Holder(1)\n    h.reset(2)\n    print(\"after\", h.item.id)\n";
    assert_eq!(vm(src), "del 1\nafter 2\ndel 2\n");
}

/// A noisy `D` and an `arg` that announces its evaluation, for the
/// reassignment-through-a-reference tests.
const NOISY_D: &str = r#"struct D(Movable):
    var v: Int

    def __init__(out self, v: Int):
        print("init", v)
        self.v = v

    def __init__(out self, *, deinit move: Self):
        self.v = move.v

    def __deinit__(deinit self):
        print("del", self.v)


def arg(v: Int) -> Int:
    print("arg", v)
    return v


"#;

#[test]
fn mut_parameter_reassignment_destroys_the_old_value_at_its_last_use() {
    // A whole write through a `mut` parameter or receiver defines it, as
    // upstream tracks argument memory: the old value dies after its last
    // read, at the entry when nothing reads it, at a loop body's or an `if`
    // arm's entry, and never after a move out, as the pin prints.
    let src = format!(
        r#"{NOISY_D}struct W(Movable):
    var d: D

    def __init__(out self, var d: D):
        self.d = d^

    def reset(mut self, v: Int):
        self = Self(D(arg(v)))


def unread(mut d: D):
    print("before")
    d = D(arg(9))


def read(mut d: D):
    d = D(arg(1) + d.v)


def looped(mut d: D):
    for i in range(2):
        print("iter", i)
        d = D(arg(10 + i))


def guarded(mut d: D, c: Bool):
    print("before")
    if c:
        print("then")
        d = D(arg(20))


def moved(mut d: D):
    var t = d^
    print("moved")
    d = D(arg(30))
    print("t", t.v)


def main():
    var w = D(6)
    unread(w)
    read(w)
    looped(w)
    guarded(w, True)
    guarded(w, False)
    moved(w)
    var x = W(D(40))
    x.reset(41)
    print("end", w.v, x.d.v)
"#
    );
    assert_eq!(
        vm(&src),
        "init 6\ndel 6\nbefore\narg 9\ninit 9\narg 1\ndel 9\ninit 10\ndel 10\niter 0\narg 10\ninit 10\ndel 10\niter 1\narg 11\ninit 11\nbefore\ndel 11\nthen\narg 20\ninit 20\nbefore\nmoved\narg 30\ninit 30\nt 20\ndel 20\ninit 40\ndel 40\narg 41\ninit 41\nend 30 41\ndel 41\ndel 30\n"
    );
}

#[test]
fn raising_reassignment_through_a_mut_parameter_destroys_after_the_call() {
    // The raise edge hands the parameter back whole, so the old value dies
    // after the raising call, on its normal path alone.
    let src = format!(
        r#"{NOISY_D}def make(v: Int) raises -> D:
    if v < 0:
        raise Error("neg")
    return D(v)


def renew(mut d: D, v: Int) raises:
    print("start")
    d = make(v)


def main():
    var w = D(1)
    try:
        renew(w, 2)
        renew(w, -1)
    except e:
        print("raised", e, w.v)
"#
    );
    assert_eq!(
        vm(&src),
        "init 1\nstart\ninit 2\ndel 1\nstart\nraised neg 2\ndel 2\n"
    );
}

#[test]
fn ref_binding_reassignment_destroys_before_the_in_place_initializer() {
    // A write through a `ref` binding destroys the old value at the write,
    // after the initializer's operands and before the call or move that
    // fills the place, as upstream's indirect `checkDef` does.
    let src = format!(
        r#"{NOISY_D}def make(v: Int) -> D:
    print("make", v)
    return D(v)


def main():
    var x = D(1)
    ref r = x
    r = D(arg(2))
    r = make(arg(3))
    var y = D(4)
    r = y^
    for i in range(2):
        r = D(arg(10 + i))
    print("after", x.v)
"#
    );
    assert_eq!(
        vm(&src),
        "init 1\narg 2\ndel 1\ninit 2\narg 3\ndel 2\nmake 3\ninit 3\ninit 4\ndel 3\narg 10\ndel 4\ninit 10\narg 11\ndel 10\ninit 11\nafter 11\ndel 11\n"
    );
}

#[test]
fn each_value_dropped_at_its_own_last_use() {
    // Two independently-used values are each destroyed at their own last use, so
    // the teardown is interleaved with the body — not batched at the end.
    let src = format!(
        "{RES}def main():\n    var a: Res = Res(1)\n    print(\"use a\", a.id)\n    var b: Res = Res(2)\n    print(\"use b\", b.id)\n    print(\"done\")\n"
    );
    assert_eq!(vm(&src), "use a 1\ndel 1\nuse b 2\ndel 2\ndone\n");
}

#[test]
fn transferred_value_is_dropped_once_at_destination() {
    // `b = a^` moves the value; it is destroyed once, after the `print` call
    // that reads its field (an owner whose field feeds a call outlives the
    // call, as in the pinned Mojo) — the moved source `a` is not dropped (no
    // double-free).
    let src = format!(
        "{RES}def main():\n    var a: Res = Res(5)\n    var b: Res = a^\n    print(b.id)\n"
    );
    let out = vm(&src);
    assert_eq!(
        out.matches("del 5").count(),
        1,
        "moved value dropped exactly once"
    );
    assert_eq!(out, "5\ndel 5\n");
}

#[test]
fn partially_moved_field_is_dropped_once_at_its_new_owner() {
    // `p.a^` moves one field out to `x`; the moved field is destroyed exactly once
    // — at `x`'s last use — and the reinitialized field is destroyed with the
    // rest of `p`.
    let src = "@fieldwise_init\nstruct Inner:\n    var id: Int\n    def __deinit__(deinit self):\n        print(\"del\", self.id)\n\n@fieldwise_init\nstruct Pair:\n    var a: Inner\n    var b: Inner\n\ndef main():\n    var p: Pair = Pair(Inner(1), Inner(2))\n    var x: Inner = p.a^\n    print(\"x =\", x.id)\n    p.a = Inner(3)\n    print(\"b =\", p.b.id)\n";
    let out = vm(src);
    assert_eq!(
        out.matches("del 1").count(),
        1,
        "moved field dropped exactly once"
    );
    assert_eq!(
        out.matches("del 2").count(),
        1,
        "retained field dropped once"
    );
    // `x` (Inner 1) dies after the `print` reading `x.id`; `p` (Inner 3, then
    // Inner 2) after the one reading `p.b.id`.
    assert_eq!(out, "x = 1\ndel 1\nb = 2\ndel 3\ndel 2\n");
}

#[test]
fn fields_drop_in_declaration_order() {
    // Destroying a struct runs its `__deinit__`, whose body destroys the
    // receiver's fields at their last use — an unused field at entry, in
    // declaration order (Mojo's order) — before the destructor's own statements.
    let src = "@fieldwise_init\nstruct Inner:\n    var id: Int\n    def __deinit__(deinit self):\n        print(\"del inner\", self.id)\n\n@fieldwise_init\nstruct Outer:\n    var a: Inner\n    var b: Inner\n    def __deinit__(deinit self):\n        print(\"del outer\")\n\ndef main():\n    var o: Outer = Outer(Inner(1), Inner(2))\n    print(o.a.id)\n";
    // Field `a` (Inner 1), then `b` (Inner 2), then the destructor's `del outer`.
    assert_eq!(vm(src), "1\ndel inner 1\ndel inner 2\ndel outer\n");
}

#[test]
fn nominal_tuple_field_elements_drop_once_in_mojo_order() {
    let src = format!(
        "{MOVABLE_NOISY}@fieldwise_init\nstruct Holder:\n    var storage: Tuple[Noisy, Noisy]\n\ndef main():\n    var holder = Holder((Noisy(1), Noisy(2)))\n    print(\"use\", holder.storage[0].id)\n    var keep_alive = holder.storage[1].id\n"
    );
    assert_eq!(vm(&src), "use 1\ndrop 1\ndrop 2\n");
}

#[test]
fn nested_nominal_tuple_fields_are_recursively_droppable() {
    let src = format!(
        "{MOVABLE_NOISY}@fieldwise_init\nstruct Nested:\n    var storage: Tuple[Int, Tuple[Noisy, Noisy], Noisy]\n\ndef main():\n    var value = Nested((0, (Noisy(3), Noisy(4)), Noisy(5)))\n    print(\"use\", value.storage[0])\n    ref last = value.storage[2]\n    var keep_alive = last.id\n"
    );
    assert_eq!(vm(&src), "use 0\ndrop 3\ndrop 4\ndrop 5\n");
}

#[test]
fn direct_nominal_tuple_elements_drop_left_to_right() {
    let src = format!(
        "{MOVABLE_NOISY}def main():\n    var values = (Noisy(11), Noisy(12))\n    ref first = values[0]\n    print(\"use\", first.id)\n    ref second = values[1]\n    var keep_alive = second.id\n"
    );
    assert_eq!(vm(&src), "use 11\ndrop 11\ndrop 12\n");
}

#[test]
fn noncopyable_nominal_tuple_element_transfer_is_rejected() {
    let src = format!(
        "{MOVABLE_NOISY}def main():\n    var values = (Noisy(13), Noisy(14))\n    var first = values[0]^\n    print(first.id)\n"
    );
    let error = compile_error(&src);
    assert!(
        error.contains("does not designate a value with an origin"),
        "got {error}"
    );
}

#[test]
fn noncopyable_field_below_nominal_tuple_index_is_rejected() {
    let src = format!(
        "{MOVABLE_NOISY}@fieldwise_init\nstruct Wrapped:\n    var item: Noisy\n\ndef main():\n    var values = (Wrapped(Noisy(15)),)\n    var item = values[0].item^\n    print(item.id)\n"
    );
    let error = compile_error(&src);
    assert!(
        error.contains("does not designate a value with an origin"),
        "got {error}"
    );
}

#[test]
fn copyable_nominal_tuple_element_transfer_remains_a_copy() {
    let src = "def main():\n    var values = (13, 14)\n    var first = values[0]^\n    print(first, values[0])\n";
    assert_eq!(vm(src), "13 13\n");
}

#[test]
fn moved_variadic_pack_becomes_tuple_storage_without_double_drop() {
    let src = format!(
        "{MOVABLE_NOISY}struct PackHolder[*Ts: Movable & Deinitable](Movable):\n    var storage: Tuple[*Self.Ts]\n\n    def __init__(out self, var *args: *Self.Ts):\n        self.storage = Tuple(*args^)\n\ndef main():\n    var value = PackHolder[Noisy, Int](Noisy(7), 9)\n    print(\"use\", value.storage[1])\n    var keep_alive = value.storage[1]\n"
    );
    let compiler = Compiler::default().with_snippet_module_scope();
    let compiled = compiler
        .compile_source(&src, Path::new("drops_test.mojo"))
        .expect("compile heterogeneous pack transfer");
    let output = compiler.execute(&compiled).expect("vm run failed").output;
    assert_eq!(output, "use 9\ndrop 7\n");
    assert_eq!(output.matches("drop 7").count(), 1);
}

#[test]
fn homogeneous_tuple_variadic_uses_private_runtime_pack_storage() {
    let src = "def show(*items: Tuple[Int, Int]):\n    print(len(items))\n    var first = items[0]\n    var second = items[1]\n    print(first[1])\n    print(second[0])\n\ndef main():\n    show((1, 2), (3, 4))\n";
    assert_eq!(vm(src), "2\n2\n3\n");
}

#[test]
fn tuple_field_droppable_is_cleaned_on_early_and_normal_edges() {
    let src = format!(
        "{MOVABLE_NOISY}@fieldwise_init\nstruct Holder:\n    var storage: Tuple[Noisy, Int]\n\ndef run(flag: Bool):\n    var value = Holder((Noisy(8), 0))\n    if flag:\n        print(\"early\")\n        return\n    print(\"normal\", value.storage[1])\n\ndef main():\n    run(True)\n    run(False)\n"
    );
    let output = vm(&src);
    assert_eq!(output, "drop 8\nearly\nnormal 0\ndrop 8\n");
    assert_eq!(output.matches("drop 8").count(), 2);
}

#[test]
fn tuple_field_is_cleaned_on_a_raising_try_edge() {
    let src = format!(
        "{MOVABLE_NOISY}@fieldwise_init\nstruct Holder:\n    var storage: Tuple[Noisy, Int]\n\ndef run(flag: Bool):\n    try:\n        var value = Holder((Noisy(10), 0))\n        if flag:\n            print(\"raising\")\n            raise \"boom\"\n        print(\"normal\", value.storage[1])\n    except e:\n        print(\"caught\")\n\ndef main():\n    run(True)\n"
    );
    let output = vm(&src);
    // The raising arm never reads `value`, so it dies on entry, as on the pin.
    assert_eq!(output, "drop 10\nraising\ncaught\n");
    assert_eq!(output.matches("drop 10").count(), 1);
}

#[test]
fn owned_parameter_is_dropped_by_the_callee() {
    // `consume(a^)` transfers `a` to a `var` parameter: the value is destroyed
    // once, inside the callee (after the `print` its field feeds) — not by the
    // caller, and not twice. Consuming parameter ownership is what makes this
    // expressible.
    let src = format!(
        "{RES}def consume(var t: Res):\n    print(\"consuming\", t.id)\n\ndef main():\n    var a: Res = Res(1)\n    consume(a^)\n    print(\"done\")\n"
    );
    let out = vm(&src);
    assert_eq!(out.matches("del 1").count(), 1, "destroyed exactly once");
    assert_eq!(out, "consuming 1\ndel 1\ndone\n");
}

#[test]
fn borrowed_parameter_is_not_dropped_by_the_callee() {
    // A plain (borrowed) parameter is owned by the caller: the callee does not drop
    // it, so the destructor runs once — at the caller's last use of `a`.
    let src = format!(
        "{RES}def peek(t: Res) -> Int:\n    return t.id\n\ndef main():\n    var a: Res = Res(2)\n    var n: Int = peek(a)\n    print(n)\n"
    );
    let out = vm(&src);
    assert_eq!(
        out.matches("del 2").count(),
        1,
        "destroyed exactly once (by the caller)"
    );
}

#[test]
#[ignore = "R1323: an `UnsafeAnyOrigin` value does not yet keep every other local alive"]
fn rebinding_reference_aggregate_releases_each_owner_generation_once() {
    let src = "@fieldwise_init\nstruct Owner:\n    var n: Int\n    def __deinit__(deinit self):\n        print(\"drop\", self.n)\n\n@fieldwise_init\nstruct Borrowed[origin: Origin[mut=True]]:\n    var ptr: Pointer[Owner, Self.origin]\n\ndef main():\n    var x = Owner(1)\n    var y = Owner(2)\n    var box: Borrowed[MutUnsafeAnyOrigin] = Borrowed(Pointer(to=x))\n    print(box.ptr[0].n)\n    box = Borrowed(Pointer(to=y))\n    print(\"rebound\")\n    print(box.ptr[0].n)\n";
    // A value at `MutUnsafeAnyOrigin` keeps every other local alive while
    // it lives, as at the pin.
    assert_eq!(vm(src), "1\nrebound\n2\ndrop 2\ndrop 1\n");
}

#[test]
fn runtime_reference_owner_drops_after_the_consuming_call() {
    let src = "@fieldwise_init\nstruct Owner:\n    var n: Int\n    def __deinit__(deinit self):\n        print(\"drop\", self.n)\n\ndef borrow(ref owner: Owner) -> ref[origin_of(owner.n)] Int:\n    return owner.n\n\ndef main():\n    var owner = Owner(1)\n    ref view = borrow(owner)\n    print(view)\n    print(\"after\")\n";
    assert_eq!(vm(src), "1\ndrop 1\nafter\n");
}

#[test]
#[ignore = "R1323: an `UnsafeAnyOrigin` value does not yet keep every other local alive"]
fn branch_rebinding_reference_aggregate_does_not_double_drop_owners() {
    let src = "@fieldwise_init\nstruct Owner:\n    var n: Int\n    def __deinit__(deinit self):\n        print(\"drop\", self.n)\n\n@fieldwise_init\nstruct Borrowed[origin: Origin[mut=True]]:\n    var ptr: Pointer[Owner, Self.origin]\n\ndef run(flag: Bool):\n    var x = Owner(1)\n    var y = Owner(2)\n    var box: Borrowed[MutUnsafeAnyOrigin] = Borrowed(Pointer(to=x))\n    if flag:\n        box = Borrowed(Pointer(to=y))\n    print(box.ptr[0].n)\n\ndef main():\n    run(True)\n    run(False)\n";
    let output = vm(src);
    // After the `if`, `box` may borrow either owner, so both live until its
    // last use, as on the pin.
    assert_eq!(output, "2\ndrop 2\ndrop 1\n1\ndrop 2\ndrop 1\n");
    assert_eq!(
        output.matches("drop 1").count(),
        2,
        "each owner 1 dropped once"
    );
    assert_eq!(
        output.matches("drop 2").count(),
        2,
        "each owner 2 dropped once"
    );
}

#[test]
fn destructor_less_values_have_no_observable_drop() {
    // A struct without `__deinit__`, and scalars, drop silently — nothing printed.
    let src = "@fieldwise_init\nstruct Plain:\n    var x: Int\n\ndef main():\n    var p: Plain = Plain(1)\n    var n: Int = 2\n    print(p.x + n)\n";
    assert_eq!(vm(src), "3\n");
}

#[test]
fn value_dying_unused_on_a_branch_is_dropped_on_that_edge() {
    // `a` is used on the `if` arm but not the fall-through: on each path it is
    // destroyed exactly once — at its last use on the taken arm, or on the edge
    // where it dies unused (cross-branch drop elaboration; no leak, no double-free).
    let prog = |flag: &str| {
        format!(
            "{RES}def main():\n    var flag: Bool = {flag}\n    var a: Res = Res(1)\n    if flag:\n        print(\"used\", a.id)\n    print(\"done\")\n"
        )
    };
    assert_eq!(vm(&prog("True")), "used 1\ndel 1\ndone\n");
    assert_eq!(vm(&prog("False")), "del 1\ndone\n");
}

#[test]
fn del_in_a_loop_runs_each_iteration() {
    // A value constructed and destroyed inside a loop body is torn down every
    // iteration (ASAP), not once at the end.
    let src = format!(
        "{RES}def main():\n    for i in range(3):\n        var r: Res = Res(i)\n        print(\"iter\", r.id)\n"
    );
    assert_eq!(vm(&src), "iter 0\ndel 0\niter 1\ndel 1\niter 2\ndel 2\n");
}

#[test]
fn return_from_owned_iteration_drops_the_current_and_residual_elements() {
    let src = "struct Item(Movable):\n    var value: Int\n    def __init__(out self, value: Int):\n        self.value = value\n    def __init__(out self, *, deinit move: Self):\n        self.value = move.value\n    def __deinit__(deinit self):\n        print(\"drop\", self.value)\n\ndef first_two() -> Int:\n    var items = [Item(1), Item(2), Item(3)]\n    for var item in items^:\n        print(\"take\", item.value)\n        if item.value == 2:\n            return item.value\n    return -1\n\ndef main():\n    print(\"returned\", first_two())\n    print(\"done\")\n";
    assert_eq!(
        vm(src),
        "take 1\ndrop 1\ntake 2\ndrop 2\ndrop 3\nreturned 2\ndone\n"
    );
}

#[test]
fn return_from_owned_iteration_runs_finally_before_iterator_cleanup() {
    let src = "struct Item(Movable):\n    var value: Int\n    def __init__(out self, value: Int):\n        self.value = value\n    def __init__(out self, *, deinit move: Self):\n        self.value = move.value\n    def __deinit__(deinit self):\n        print(\"drop\", self.value)\n\ndef first_two() -> Int:\n    var items = [Item(1), Item(2), Item(3)]\n    for var item in items^:\n        try:\n            print(\"take\", item.value)\n            if item.value == 2:\n                return item.value\n        finally:\n            print(\"finally\", item.value)\n    return -1\n\ndef main():\n    print(\"returned\", first_two())\n    print(\"done\")\n";
    assert_eq!(
        vm(src),
        "take 1\nfinally 1\ndrop 1\ntake 2\nfinally 2\ndrop 2\ndrop 3\nreturned 2\ndone\n"
    );
}

#[test]
fn del_runs_when_a_try_body_is_left() {
    // A value constructed in a `try` body dies at its last use — the `.id`
    // load feeding the print — exactly as the same code outside a `try`, and
    // exactly once on both the raising and the normal path.
    let raising = format!(
        "{RES}def main():\n    try:\n        var r: Res = Res(1)\n        print(\"have\", r.id)\n        raise \"boom\"\n    except e:\n        print(\"caught\")\n    print(\"done\")\n"
    );
    assert_eq!(vm(&raising), "have 1\ndel 1\ncaught\ndone\n");

    let normal = format!(
        "{RES}def main():\n    try:\n        var r: Res = Res(2)\n        print(\"have\", r.id)\n    except e:\n        print(\"caught\")\n    print(\"done\")\n"
    );
    assert_eq!(vm(&normal), "have 2\ndel 2\ndone\n");
}

#[test]
fn try_region_locals_die_inside_their_region() {
    // A slot only a `try`'s regions define is scoped to the `try`: a handler
    // local dies at its last use, not round the loop; the caught error dies
    // in its handler, and an unread one on arrival; nothing dies twice.
    // The expected output is the pin's.
    let src = "struct Boom(Writable, Movable):\n    var n: Int\n    def __init__(out self, n: Int):\n        self.n = n\n    def __deinit__(deinit self):\n        print(\"del boom\", self.n)\n    def write_to(self, mut writer: Some[Writer]):\n        writer.write(\"Boom(\", self.n, \")\")\n\nstruct Res(Movable):\n    var n: Int\n    def __init__(out self, n: Int):\n        self.n = n\n    def __deinit__(deinit self):\n        print(\"del res\", self.n)\n\ndef fail(n: Int) raises Boom:\n    if n > 0:\n        raise Boom(n)\n    print(\"ok\", n)\n\ndef main():\n    var outer = Res(0)\n    for i in range(3):\n        try:\n            fail(i)\n            print(\"body\", outer.n)\n        except e:\n            var local = Res(10 + i)\n            print(\"caught\", e.n, local.n)\n        print(\"after\", i)\n    try:\n        fail(5)\n    except e:\n        pass\n    print(\"after pass\")\n    try:\n        fail(0)\n    except e:\n        print(\"never\")\n    else:\n        var r = Res(7)\n        print(\"else\", r.n)\n    finally:\n        var g = Res(8)\n        print(\"finally\", g.n)\n    print(\"end\")\n";
    assert_eq!(
        vm(src),
        "ok 0\nbody 0\nafter 0\ncaught 1 11\ndel res 11\ndel boom 1\nafter 1\ncaught 2 12\ndel res 12\ndel boom 2\nafter 2\ndel res 0\ndel boom 5\nafter pass\nok 0\nelse 7\ndel res 7\nfinally 8\ndel res 8\nend\n"
    );
}

// Copyable/Movable printing struct plus raising helpers for the try-region
// per-instruction drop-elaboration tests.
const TRY_NOISY: &str = "struct Noisy(Deinitable, Movable, Copyable):\n    var tag: Int\n    def __init__(out self, tag: Int):\n        self.tag = tag\n    def __deinit__(deinit self):\n        print(\"deinit\", self.tag)\n\ndef may(x: Int) raises -> Int:\n    if x < 0:\n        raise Error(\"neg\")\n    return x\n\ndef make(x: Int) raises -> Noisy:\n    if x < 0:\n        raise Error(\"neg\")\n    return Noisy(x)\n\n";

#[test]
fn overwritten_try_rebind_value_drops_at_the_rebind() {
    // Rebinding an outer variable inside a `try` body destroys the overwritten
    // value between the constructing call and the rebind — on the normal path
    // only. When the call raises, the drop is skipped and the handler (and the
    // code after the block) still observes the original value.
    let src = format!(
        "{TRY_NOISY}def probe(x: Int):\n    var n = Noisy(1)\n    try:\n        n = make(x)\n    except e:\n        print(\"caught\")\n    print(\"post\", n.tag)\n\ndef main():\n    probe(7)\n    probe(-1)\n"
    );
    assert_eq!(
        vm(&src),
        "deinit 1\npost 7\ndeinit 7\ncaught\npost 1\ndeinit 1\n"
    );
}

#[test]
fn try_raise_edge_destroys_live_values_in_reverse_declaration_order() {
    // A raise inside a `try` destroys the body's live values newest
    // declaration first: two temporaries of a raising call, a named local
    // beside them, and a variable declared before another but initialized
    // after it.
    let src = format!(
        "{TRY_NOISY}def g(a: Noisy, b: Noisy) raises -> Int:\n    return may(-b.tag)\n\ndef main():\n    try:\n        var x = g(Noisy(1), Noisy(9))\n        print(x)\n    except e:\n        print(\"caught\")\n    try:\n        var a = Noisy(5)\n        var x = g(Noisy(1), Noisy(9))\n        print(a.tag, x)\n    except e:\n        print(\"caught\")\n    try:\n        var a: Noisy\n        var b = Noisy(2)\n        a = Noisy(1)\n        var n = may(-1)\n        print(a.tag, b.tag, n)\n    except e:\n        print(\"caught\")\n"
    );
    assert_eq!(
        vm(&src),
        "deinit 9\ndeinit 1\ncaught\ndeinit 9\ndeinit 1\ndeinit 5\ncaught\ndeinit 2\ndeinit 1\ncaught\n"
    );
}

#[test]
fn copy_construction_at_last_use_moves_its_source() {
    // A named struct's `copy=` construction moves a temporary, a dying
    // local, a `var` parameter, or a source about to be reassigned; a source
    // read afterwards and a type parameter's `T(copy=x)` still copy.
    let src = "struct S(Copyable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __init__(out self, *, copy: Self):\n        self.v = copy.v + 100\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n\ndef own(var s: S) -> S:\n    return S(copy=s)\n\ndef gen[T: Copyable & Deinitable](var x: T) -> T:\n    return T(copy=x)\n\ndef main():\n    var a = S(copy=S(1))\n    print(\"a\", a.v)\n    var s = S(2)\n    var d = S(copy=s)\n    print(\"d\", d.v)\n    var o = own(S(3))\n    print(\"o\", o.v)\n    var r = S(4)\n    var t = S(copy=r)\n    r = S(5)\n    print(\"t\", t.v, r.v)\n    var k = S(6)\n    var kk = S(copy=k)\n    print(\"k\", kk.v, k.v)\n    var g = gen(S(7))\n    print(\"g\", g.v)\n";
    assert_eq!(
        vm(src),
        "a 1\ndel 1\nd 2\ndel 2\no 3\ndel 3\nt 4 5\ndel 4\ndel 5\nk 106 6\ndel 106\ndel 6\ndel 7\ng 107\ndel 107\n"
    );
}

#[test]
fn transfer_into_owned_argument_runs_no_move_initializer() {
    // An owned parameter takes a `^` argument's or receiver's storage, and a
    // copy construction it takes at its source's last use forwards that
    // source; a binding still moves into new storage.
    let src = "struct M(Copyable, Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __init__(out self, *, copy: Self):\n        self.v = copy.v + 100\n    def __init__(out self, *, deinit move: Self):\n        self.v = move.v + 1000\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n    def consume(var self):\n        print(\"consume\", self.v)\n\ndef take(var s: M):\n    print(\"take\", s.v)\n\ndef main():\n    var x = M(1)\n    take(x^)\n    var a = M(2)\n    a^.consume()\n    var y = M(3)\n    take(M(copy=y))\n    var c = M(4)\n    var b = c^\n    print(\"b\", b.v)\n";
    assert_eq!(
        vm(src),
        "take 1\ndel 1\nconsume 2\ndel 2\ntake 3\ndel 3\nb 1004\ndel 1004\n"
    );
}

#[test]
fn copy_construction_read_argument_lends_its_source() {
    // A read parameter that takes a copy construction at its source's last
    // use borrows the source's storage, which dies when the call returns,
    // inside a `try` too; a source read afterwards still copies, and a
    // raising argument after the construction makes it a move.
    let src = "struct M(Copyable, Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __init__(out self, *, copy: Self):\n        self.v = copy.v + 100\n    def __init__(out self, *, deinit move: Self):\n        self.v = move.v + 1000\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n\ndef boom(x: Int) raises -> Int:\n    raise Error(\"boom\")\n\ndef show(s: M):\n    print(\"show\", s.v)\n\ndef show_n(s: M, n: Int):\n    print(\"show_n\", s.v, n)\n\ndef show_r(s: M) raises:\n    print(\"show_r\", s.v)\n    raise Error(\"r\")\n\ndef main():\n    var a = M(1)\n    show(M(copy=a))\n    var b = M(2)\n    show(M(copy=b))\n    print(\"b\", b.v)\n    var c = M(3)\n    try:\n        show_n(M(copy=c), boom(1))\n    except e:\n        print(\"caught\", e)\n    var d = M(4)\n    try:\n        show_r(M(copy=d))\n    except e:\n        print(\"caught\", e)\n";
    assert_eq!(
        vm(src),
        "show 1\ndel 1\nshow 102\ndel 102\nb 2\ndel 2\ndel 1003\ncaught boom\nshow_r 4\ndel 4\ncaught r\n"
    );
}

#[test]
fn copy_construction_read_receiver_lends_its_source() {
    // A read receiver that takes a copy construction at its source's last
    // use borrows the source's storage, which dies when the call returns,
    // inside a `try` too; a source read afterwards still copies, a raising
    // argument after the receiver makes it a move, and a `ref self`
    // receiver keeps the move.
    let src = "struct M(Copyable, Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __init__(out self, *, copy: Self):\n        self.v = copy.v + 100\n    def __init__(out self, *, deinit move: Self):\n        self.v = move.v + 1000\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n    def show(self):\n        print(\"show\", self.v)\n    def show_n(self, n: Int):\n        print(\"show_n\", self.v, n)\n    def show_r(self) raises:\n        print(\"show_r\", self.v)\n        raise Error(\"r\")\n    def peek(ref self) -> Int:\n        return self.v\n\ndef boom(x: Int) raises -> Int:\n    raise Error(\"boom\")\n\ndef main():\n    var a = M(1)\n    M(copy=a).show()\n    var b = M(2)\n    M(copy=b).show()\n    print(\"b\", b.v)\n    var c = M(3)\n    try:\n        M(copy=c).show_n(boom(1))\n    except e:\n        print(\"caught\", e)\n    var d = M(4)\n    try:\n        M(copy=d).show_r()\n    except e:\n        print(\"caught\", e)\n    var f = M(5)\n    print(M(copy=f).peek())\n";
    assert_eq!(
        vm(src),
        "show 1\ndel 1\nshow 102\ndel 102\nb 2\ndel 2\ndel 1003\ncaught boom\nshow_r 4\ndel 4\ncaught r\ndel 1005\n1005\n"
    );
}

#[test]
fn read_temporary_outlives_conditional_argument() {
    // A read temporary loaded before a later conditional argument's branch is
    // consumed by the call in the join block, so it dies when the call
    // returns: at top level, inside a `try`, round a loop, and as a receiver.
    let src = "struct M(Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n\nstruct H(Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def show(self, n: Int):\n        print(\"H.show\", self.v, n)\n    def __deinit__(deinit self):\n        print(\"del H\", self.v)\n\ndef show_n(s: M, n: Int):\n    print(\"show_n\", s.v, n)\n\ndef main():\n    var c = True\n    show_n(M(2), 3 if c else 4)\n    try:\n        show_n(M(7), 3 if c else 4)\n    except e:\n        print(e)\n    for i in range(2):\n        show_n(M(10 + i), 1 if c else 0)\n    H(9).show(3 if c else 4)\n";
    assert_eq!(
        vm(src),
        "show_n 2 3\ndel 2\nshow_n 7 3\ndel 7\nshow_n 10 1\ndel 10\nshow_n 11 1\ndel 11\nH.show 9 3\ndel H 9\n"
    );
}

#[test]
fn conditional_expression_result_is_taken_not_copied() {
    // Each arm moves its value into the conditional's owned result once (a
    // `^` arm by its own move, a temporary or an explicit copy by a move out
    // of it), as the pin does, and its consumer takes it as any other
    // temporary: an owned parameter or binding takes its storage, and a read
    // parameter borrows it until the call returns.
    let src = "struct M(Copyable, Movable):\n    var v: Int\n    def __init__(out self, v: Int):\n        self.v = v\n    def __init__(out self, *, copy: Self):\n        self.v = copy.v + 100\n    def __init__(out self, *, deinit move: Self):\n        self.v = move.v + 1000\n    def __deinit__(deinit self):\n        print(\"del\", self.v)\n\ndef take(var s: M):\n    print(\"take\", s.v)\n\ndef look(s: M):\n    print(\"look\", s.v)\n\ndef bind_ref(ref r: M, c: Bool):\n    var t = r.copy() if c else M(3)\n    print(\"t\", t.v)\n\ndef main():\n    var y = M(4)\n    var z = M(5)\n    take(y^ if z.v > 0 else z^)\n    var a = M(1)\n    var b = M(2)\n    var r = a^ if b.v > 0 else b^\n    print(\"r\", r.v)\n    var c = M(6)\n    var d = M(7)\n    look(c^ if d.v > 0 else d^)\n    take(M(10) if r.v > 0 else M(11))\n    var g = M(30)\n    bind_ref(g, True)\n    print(\"g\", g.v)\n";
    assert_eq!(
        vm(src),
        "del 5\ntake 1004\ndel 1004\ndel 2\nr 1001\ndel 7\nlook 1006\ndel 1006\ndel 1001\ntake 1010\ndel 1010\nt 1130\ndel 1130\ng 30\ndel 30\n"
    );
}

#[test]
fn looped_try_destroys_call_temporaries_when_the_call_returns() {
    // Inside a loop, a `try` body's call temporaries still die when the call
    // returns, before its result is printed: the `try` does not hold its own
    // body's locals live round the back edge.
    let src = format!(
        "{TRY_NOISY}def g(a: Noisy, b: Noisy) raises -> Int:\n    return may(a.tag + b.tag)\n\ndef main():\n    for i in range(2):\n        try:\n            print(g(Noisy(i), Noisy(2)))\n        except e:\n            print(\"caught\")\n"
    );
    assert_eq!(vm(&src), "deinit 2\ndeinit 0\n2\ndeinit 2\ndeinit 1\n3\n");
}

#[test]
fn silent_try_rebind_drops_the_old_value_before_the_region() {
    // When nothing before the rebind can raise (a `^` move is provably
    // silent), the overwritten value is unobservable on every region path and
    // dies on the entry edge, immediately before the `try`.
    let src = format!(
        "{TRY_NOISY}def main():\n    var keep = Noisy(1)\n    var n = Noisy(2)\n    try:\n        n = keep^\n    except e:\n        pass\n    print(\"post\", n.tag)\n"
    );
    assert_eq!(vm(&src), "deinit 2\npost 1\ndeinit 1\n");
}

#[test]
fn dead_rebinds_in_handler_else_and_finally_regions_are_dropped() {
    // A value rebound in an `except`/`else`/`finally` region and never read
    // afterward runs its destructor inside the region (the scope-exit cleanup
    // runs before those regions, so only per-instruction drops can reach it).
    let handler = format!(
        "{TRY_NOISY}def main():\n    var a = Noisy(1)\n    try:\n        a = make(-1)\n    except e:\n        a = Noisy(3)\n        print(\"handled\")\n    print(\"done\")\n"
    );
    assert_eq!(vm(&handler), "deinit 1\ndeinit 3\nhandled\ndone\n");

    let orelse = format!(
        "{TRY_NOISY}def main():\n    var a = Noisy(1)\n    try:\n        a = make(7)\n    except e:\n        print(\"caught\")\n    else:\n        a = Noisy(3)\n        print(\"else\")\n    print(\"done\")\n"
    );
    assert_eq!(vm(&orelse), "deinit 1\ndeinit 7\ndeinit 3\nelse\ndone\n");

    // The unused outer variable itself dies at its definition (ordinary
    // top-level ASAP timing); the `finally` rebind is the region-owned drop.
    let finally = format!(
        "{TRY_NOISY}def main():\n    var a = Noisy(1)\n    try:\n        print(\"body\")\n    finally:\n        a = Noisy(3)\n        print(\"fin\")\n    print(\"done\")\n"
    );
    assert_eq!(vm(&finally), "deinit 1\nbody\ndeinit 3\nfin\ndone\n");
}

#[test]
fn raise_seed_keeps_handler_observed_values_alive_through_the_body() {
    // A value the handler reads must survive every potentially-raising body
    // instruction — its in-region death lands after the *last* raising call,
    // so the handler still observes it whichever call raises. (The `deinit`
    // preceding `caught` is the handler's own ASAP drop at the `n.tag` load.)
    let src = format!(
        "{TRY_NOISY}def main():\n    var n = Noisy(1)\n    try:\n        var x = may(-1)\n        var y = may(-2)\n    except e:\n        print(\"caught\", n.tag)\n    print(\"done\")\n"
    );
    assert_eq!(vm(&src), "caught 1\ndeinit 1\ndone\n");
}

#[test]
fn owned_operands_die_on_a_later_operand_raise() {
    // The call consumes its owned operands: a raise in a later operand
    // destroys a transferred outer value and a temporary, in reverse
    // declaration order, before the handler runs.
    let src = format!(
        "{TRY_NOISY}def two(var a: Noisy, var b: Noisy, n: Int):\n    pass\n\ndef main():\n    var x = Noisy(1)\n    try:\n        two(x^, Noisy(2), may(-1))\n    except e:\n        print(\"caught\")\n    print(\"done\")\n"
    );
    assert_eq!(vm(&src), "deinit 2\ndeinit 1\ncaught\ndone\n");
}

#[test]
fn read_borrowed_owner_outlives_the_call_inside_a_try() {
    // The borrowed-argument retention rule holds under region elaboration:
    // the owner's drop lands right after the call that borrows it, not
    // between argument evaluation and the call.
    let src = format!(
        "{TRY_NOISY}def peek(t: Noisy):\n    print(\"peek\", t.tag)\n\ndef main():\n    try:\n        var t = Noisy(2)\n        peek(t)\n        var x = may(-1)\n    except e:\n        print(\"caught\")\n    print(\"after call\")\n"
    );
    assert_eq!(vm(&src), "peek 2\ndeinit 2\ncaught\nafter call\n");
}

#[test]
fn named_destructor_call_inside_a_try_skips_the_whole_value_deinit() {
    // `h^.finish()` inside a `try` body: the call consumes its `deinit`
    // receiver — region elaboration must not splice a competing `DropVar`
    // (the whole-value `__deinit__` would double-run).
    let src = "struct Item(Movable):\n    var id: Int\n    def __init__(out self, id: Int):\n        self.id = id\n    def __init__(out self, *, deinit move: Self):\n        self.id = move.id\n    def __deinit__(deinit self):\n        print(\"drop item\", self.id)\n\nstruct Holder(Movable):\n    var item: Item\n    def __init__(out self, id: Int):\n        self.item = Item(id)\n    def __deinit__(deinit self):\n        print(\"drop holder\", self.item.id)\n    def finish(deinit self):\n        print(\"finish\", self.item.id)\n\ndef may(x: Int) raises -> Int:\n    if x < 0:\n        raise Error(\"neg\")\n    return x\n\ndef main():\n    try:\n        var h = Holder(1)\n        h^.finish()\n        var x = may(-1)\n    except e:\n        print(\"caught\")\n    print(\"done\")\n";
    assert_eq!(vm(src), "finish 1\ndrop item 1\ncaught\ndone\n");
}

#[test]
fn interior_reference_retains_its_owner_inside_a_try() {
    // Loan-aware retention inside a region: the list's last direct use is the
    // `ref` establishment, but the owner must stay alive until the reference's
    // last read — an early owner drop would print `deinit 7` before `7`.
    let src = format!(
        "{TRY_NOISY}def main():\n    try:\n        var items = [Noisy(7)]\n        ref first = items[0]\n        var x = may(4)\n        print(first.tag)\n    except e:\n        print(\"caught\")\n    print(\"done\")\n"
    );
    assert_eq!(vm(&src), "7\ndeinit 7\ndone\n");
}

#[test]
fn nested_try_rebind_drops_each_value_once() {
    // An outer variable rebound in a nested `try` body: the overwritten value
    // drops at the inner rebind, the new value at its ordinary death after
    // both blocks — exactly once each.
    let src = format!(
        "{TRY_NOISY}def main():\n    var n = Noisy(1)\n    try:\n        try:\n            n = make(7)\n        except e:\n            print(\"inner\")\n    except e:\n        print(\"outer\")\n    print(\"post\", n.tag)\n"
    );
    assert_eq!(vm(&src), "deinit 1\npost 7\ndeinit 7\n");
}

#[test]
fn ref_binding_write_through_survives_region_elaboration() {
    // A `ref` binding assigned inside a `try` writes through to the referent;
    // region drop elaboration must not vacate the handle before the write.
    let src = "def main():\n    var items = [10, 20]\n    try:\n        ref r = items[0]\n        r = 99\n    except e:\n        pass\n    print(items[0])\n";
    assert_eq!(vm(src), "99\n");
}

#[test]
fn break_crossing_try_drops_body_local_and_outer_loop_local() {
    // Two values die when a `break` escapes a `try`: a body-local (declared inside
    // the try — dropped via `Try.cleanup`) and an outer loop-body-local (declared
    // in the loop body, used inside the try — dropped via `EscapeJump.cleanup`).
    // Each is destroyed exactly once, and the loop variable survives for `finally`.
    let src = "@fieldwise_init\nstruct D:\n    var id: Int\n    def __deinit__(deinit self):\n        print(\"drop\", self.id)\n\ndef main():\n    for i in range(3):\n        var outer: D = D(10 + i)\n        try:\n            var inner: D = D(20 + i)\n            print(\"use\", outer.id, inner.id)\n            if i == 1:\n                break\n        finally:\n            print(\"fin\", i)\n    print(\"done\")\n";
    let out = vm(src);
    // i=0: normal iteration — inner drops at its last use, outer after the try.
    // i=1: break — inner (body-local) and outer (loop-local) both drop, once each.
    assert_eq!(
        out.matches("drop 21").count(),
        1,
        "body-local of the break iteration dropped once"
    );
    assert_eq!(
        out.matches("drop 11").count(),
        1,
        "outer loop-local of the break iteration dropped once"
    );
    assert!(
        out.ends_with("fin 1\ndone\n"),
        "finally reads the loop var, then done:\n{out}"
    );
    // No iteration 2 (broke at i=1); its values never constructed.
    assert_eq!(out.matches("drop 12").count(), 0);
}

#[test]
fn local_declared_before_try_and_assigned_inside_survives_the_body() {
    // `x` is declared outside the `try`, so the body's exit does not destroy
    // it; `y` is declared inside the body, so the body's exit does.
    let src = format!(
        "{RES}def may(x: Int) raises -> Int:\n    if x > 5:\n        raise Error(\"big\")\n    return x\n\ndef main():\n    var x: Res\n    try:\n        x = Res(may(0))\n        var y: Res\n        y = Res(may(1))\n        print(\"in\", y.id)\n    except e:\n        return\n    print(\"after\", x.id)\n"
    );
    assert_eq!(vm(&src), "in 1\ndel 1\nafter 0\ndel 0\n");
}

#[test]
fn deinit_move_source_consumes_residual_field_without_running_its_destructor() {
    // A `deinit` move-source parameter (the `move` in `__moveinit__`) is
    // *consumed*, not destroyed: its whole-value `__deinit__` is skipped (its
    // resources moved into the receiver, so running it would double-free), but
    // a residual field left live still receives its own destruction. Here the
    // Copyable `Handle` is *copied* by the move constructor rather than
    // transferred, so both the source's and the destination's handles are live
    // and each must be released — after the argument temporary's, two more
    // "handle del 7", never a leak and never a double `box del`.
    let src = "struct Handle(Copyable, Movable):\n    var id: Int\n    def __init__(out self, id: Int):\n        self.id = id\n    def __init__(out self, *, copy: Self):\n        self.id = copy.id\n    def __deinit__(deinit self):\n        print(\"handle del\", self.id)\n\nstruct Box(Movable):\n    var h: Handle\n    def __init__(out self, h: Handle):\n        self.h = h.copy()\n    def __init__(out self, *, deinit move: Self):\n        self.h = move.h.copy()\n    def __deinit__(deinit self):\n        print(\"box del\")\n\ndef main():\n    var b1 = Box(Handle(7))\n    var b2 = b1^\n    print(\"mid\", b2.h.id)\n";
    assert_eq!(
        vm(src),
        "handle del 7\nhandle del 7\nmid 7\nhandle del 7\nbox del\n"
    );
}

// Borrowed iteration source/iterator slot split: a temporary iterable that owns
// its storage is kept live in its own slot through the loop and destroyed
// exactly once, after the loop — in-place normalization would overwrite (leak)
// it. `NumbersIter` borrows nothing observable so only the source has a
// `__deinit__`.
const ITERABLE_NUMBERS: &str = "@fieldwise_init\nstruct NumbersIter:\n    var cur: Int\n    var stop: Int\n    def __next__(mut self) raises StopIteration -> Int:\n        if self.cur >= self.stop:\n            raise StopIteration()\n        var v = self.cur\n        self.cur = self.cur + 1\n        return v\n\nstruct Numbers(Movable):\n    var stop: Int\n    def __init__(out self, stop: Int):\n        self.stop = stop\n    def __init__(out self, *, deinit move: Self):\n        self.stop = move.stop\n    def __deinit__(deinit self):\n        print(\"drop numbers\", self.stop)\n    def __iter__(self) -> NumbersIter:\n        return NumbersIter(0, self.stop)\n\n";

#[test]
fn borrowed_iteration_over_a_temporary_drops_an_unreferenced_source_asap() {
    let src = format!(
        "{ITERABLE_NUMBERS}def main():\n    for x in Numbers(3):\n        print(\"x\", x)\n    print(\"after\")\n"
    );
    assert_eq!(vm(&src), "drop numbers 3\nx 0\nx 1\nx 2\nafter\n");
}

#[test]
fn breaking_out_of_borrowed_temporary_iteration_still_drops_the_source_once() {
    let src = format!(
        "{ITERABLE_NUMBERS}def main():\n    for x in Numbers(5):\n        print(\"x\", x)\n        if x == 1:\n            break\n    print(\"after\")\n"
    );
    let out = vm(&src);
    assert_eq!(out, "drop numbers 5\nx 0\nx 1\nafter\n");
    assert_eq!(out.matches("drop numbers").count(), 1);
}

#[test]
fn a_named_source_its_iterator_cannot_refer_to_dies_after_its_last_use() {
    let src = format!(
        "{ITERABLE_NUMBERS}def main():\n    var numbers = Numbers(2)\n    for x in numbers:\n        print(\"x\", x)\n    print(\"after\")\n    var kept = Numbers(1)\n    for y in kept:\n        print(\"y\", y)\n    print(\"kept\", kept.stop)\n"
    );
    assert_eq!(
        vm(&src),
        "drop numbers 2\nx 0\nx 1\nafter\ny 0\nkept 1\ndrop numbers 1\n"
    );
}

#[test]
fn an_origin_bearing_iterator_keeps_its_temporary_source_through_the_loop() {
    let src = "struct It[mut: Bool, //, o: Origin[mut=mut]](Iterator):\n    comptime Element = Int\n    var src: Pointer[Tracked, Self.o]\n    var cur: Int\n\n    def __init__(out self, ref[Self.o] src: Tracked):\n        self.src = Pointer(to=src)\n        self.cur = 0\n\n    def __next__(mut self) raises StopIteration -> Int:\n        if self.cur >= self.src[].stop:\n            raise StopIteration()\n        self.cur += 1\n        return self.cur\n\nstruct Tracked(Movable):\n    comptime IteratorType[\n        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]\n    ] = It[iterable_origin]\n    var tag: Int\n    var stop: Int\n\n    def __init__(out self, tag: Int, stop: Int):\n        self.tag = tag\n        self.stop = stop\n\n    def __iter__(ref self) -> Self.IteratorType[origin_of(self)]:\n        return It(self)\n\n    def __deinit__(deinit self):\n        print(\"dropped\", self.tag)\n\ndef main():\n    for x in Tracked(1, 2):\n        print(\"saw\", x)\n    print(\"done\")\n";
    assert_eq!(vm(src), "saw 1\nsaw 2\ndropped 1\ndone\n");
}

#[test]
fn borrowed_comprehension_over_a_temporary_drops_the_source_once() {
    // The comprehension twin of the statement-loop split: the borrowed
    // temporary source keeps its own retained slot while the iterator object
    // is normalized into a distinct one, so the source's `__deinit__` runs
    // exactly once, immediately after the comprehension — in-place
    // normalization would overwrite (leak) it.
    let src = format!(
        "{ITERABLE_NUMBERS}def main():\n    var values = [x for x in Numbers(3)]\n    print(\"len\", len(values))\n"
    );
    let out = vm(&src);
    assert_eq!(out, "drop numbers 3\nlen 3\n");
    assert_eq!(out.matches("drop numbers").count(), 1);
}

const COPYABLE_FOO: &str = "struct Foo(Copyable):\n    var s: String\n\n    def __init__(out self, s: String):\n        self.s = s\n\n    def __init__(out self, *, copy: Self):\n        print(\"copying value\")\n        self.s = copy.s\n\n";

/// The same struct declaring `ImplicitlyCopyable` (its explicit copy
/// initializer is the conformance, as for upstream `String`): a place may be
/// implicitly copied into an owned position.
const IMPLICITLY_COPYABLE_FOO: &str = "struct Foo(ImplicitlyCopyable):\n    var s: String\n\n    def __init__(out self, s: String):\n        self.s = s\n\n    def __init__(out self, *, copy: Self):\n        print(\"copying value\")\n        self.s = copy.s\n\n";

#[test]
fn copyable_conformance_synthesizes_the_copy_method() {
    // Current Mojo's `Copyable` trait carries a default `copy()` that
    // delegates to the `__init__(out self, *, copy: Self)` copy constructor;
    // elaboration synthesizes it, so `.copy()` resolves and the user's copy
    // constructor runs exactly once per copy.
    let src = format!(
        "{COPYABLE_FOO}def main():\n    var a = Foo(\"Hello\")\n    var b = a.copy()\n    print(b.s)\n"
    );
    assert_eq!(vm(&src), "copying value\nHello\n");
}

#[test]
fn copy_construction_reads_its_source_without_a_second_copy() {
    // `Foo(copy=a)` binds `a` to the borrowed `copy: Self` parameter: the
    // constructor body is the only copy that runs — an owning value read of
    // the argument would run the user's copy constructor a second time.
    let src = format!(
        "{COPYABLE_FOO}def main():\n    var a = Foo(\"Hello\")\n    var b = Foo(copy=a)\n    print(a.s)\n    print(b.s)\n"
    );
    assert_eq!(vm(&src), "copying value\nHello\nHello\n");
}

#[test]
fn fieldwise_copyable_struct_synthesizes_copy_without_a_constructor() {
    // No explicit copy constructor: the synthesized `copy()` falls back to
    // the fieldwise copy lifecycle.
    let src = "@fieldwise_init\nstruct Point(ImplicitlyCopyable):\n    var x: Int\n    var y: Int\n\ndef main():\n    var p = Point(5, 10)\n    var q = p.copy()\n    print(q.x)\n    print(q.y)\n";
    assert_eq!(vm(src), "5\n10\n");
}

#[test]
fn aggregate_field_read_keeps_its_owner_alive_until_the_copy_runs() {
    // `a.s` loads a shallow alias of the field; the owner's ASAP drop must
    // wait for the `CopyValue` that runs the String's copy lifecycle, or the
    // copy would read freed buffer storage.
    let src = "struct Holder:\n    var s: String\n    def __init__(out self, s: String):\n        self.s = s\n\ndef main():\n    var a = Holder(String(\"Hello\"))\n    var t = a.s\n    print(t)\n";
    assert_eq!(vm(src), "Hello\n");
}

#[test]
fn read_argument_binds_by_borrow_without_a_copy() {
    // A read-convention argument is a borrow, not a copy: only the explicit
    // `return value.copy()` runs the user's copy constructor. Before the
    // borrow-read lowering the argument pass itself ran `__copyinit__` a
    // second time.
    let src = format!(
        "{COPYABLE_FOO}def ret(value: Foo) -> Foo:\n    return value.copy()\n\ndef main():\n    var a = Foo(\"Hello\")\n    var b = ret(a)\n    print(b.s)\n"
    );
    let out = vm(&src);
    assert_eq!(
        out.matches("copying value").count(),
        1,
        "only the return copies"
    );
    assert_eq!(out, "copying value\nHello\n");
}

#[test]
fn generic_read_argument_binds_by_borrow_without_a_copy() {
    // Upstream's `copy_return` example: the specialization path must borrow
    // the read argument exactly like the concrete one.
    let src = format!(
        "{COPYABLE_FOO}def copy_return[T: Copyable](value: T) -> T:\n    return value.copy()\n\ndef main():\n    var a = Foo(\"Hello\")\n    var b = copy_return(a)\n    print(b.s)\n"
    );
    assert_eq!(vm(&src), "copying value\nHello\n");
}

#[test]
fn two_shared_read_arguments_stay_legal_and_copy_free() {
    let src = format!(
        "{COPYABLE_FOO}def both(left: Foo, right: Foo):\n    print(left.s, right.s)\n\ndef main():\n    var a = Foo(\"Hello\")\n    both(a, a)\n"
    );
    assert_eq!(vm(&src), "Hello Hello\n");
}

#[test]
fn read_argument_overlapping_a_mut_argument_is_rejected() {
    // Upstream never disarms within-call exclusivity by copying a nominal
    // read argument — not even an `ImplicitlyCopyable` one (`String` rejects
    // `bump(s, s)` at the pinned head) — so `f(mut a, a)` is an aliasing
    // error for both spellings of `Foo`.
    for declaration in [COPYABLE_FOO, IMPLICITLY_COPYABLE_FOO] {
        let src = format!(
            "{declaration}def bump(mut x: Foo, y: Foo):\n    x.s = \"changed\"\n    print(y.s)\n\ndef main():\n    var a = Foo(\"Hello\")\n    bump(a, a)\n    print(a.s)\n"
        );
        let error = compile_error(&src);
        assert!(
            error.contains("aliasing values passed mutably to 'x' argument"),
            "got {error}"
        );
    }
}

#[test]
fn var_argument_still_copies_a_live_source_once() {
    // An `ImplicitlyCopyable` place passed to a `var` parameter is copied
    // exactly once (the explicit copy initializer runs); the source stays
    // live. A merely `Copyable` place must spell `a^` or `a.copy()`.
    let src = format!(
        "{IMPLICITLY_COPYABLE_FOO}def consume(var t: Foo):\n    print(\"consumed\", t.s)\n\ndef main():\n    var a = Foo(\"Hello\")\n    consume(a)\n    print(a.s)\n"
    );
    let out = vm(&src);
    assert_eq!(out.matches("copying value").count(), 1);
    assert_eq!(out, "copying value\nconsumed Hello\nHello\n");
    let rejected = format!(
        "{COPYABLE_FOO}def consume(var t: Foo):\n    print(\"consumed\", t.s)\n\ndef main():\n    var a = Foo(\"Hello\")\n    consume(a)\n    print(a.s)\n"
    );
    let error = compile_error(&rejected);
    assert!(
        error.contains("cannot be implicitly copied") && error.contains("transferring"),
        "got {error}"
    );
    let explicit = format!(
        "{COPYABLE_FOO}def consume(var t: Foo):\n    print(\"consumed\", t.s)\n\ndef main():\n    var a = Foo(\"Hello\")\n    consume(a.copy())\n    print(a.s)\n"
    );
    assert_eq!(vm(&explicit), "copying value\nconsumed Hello\nHello\n");
}

#[test]
fn mut_argument_rebinds_the_caller_place_without_a_copy() {
    // A `mut` parameter binds the caller's storage by reference; lowering the
    // actual as a lifecycle copy would run `__copyinit__` only to discard the
    // result when the VM rebinds the slot.
    let src = format!(
        "{COPYABLE_FOO}def rename(mut x: Foo):\n    x.s = \"changed\"\n\ndef main():\n    var a = Foo(\"Hello\")\n    rename(a)\n    print(a.s)\n"
    );
    assert_eq!(vm(&src), "changed\n");
}

#[test]
fn read_borrowed_owner_outlives_the_call() {
    // The borrowed argument keeps its owner alive through the call; the
    // caller's ASAP drop runs right after the call — its last use — not
    // between argument evaluation and the call.
    let src = format!(
        "{RES}def peek(t: Res):\n    print(\"peek\", t.id)\n\ndef main():\n    var t = Res(2)\n    peek(t)\n    print(\"after call\")\n"
    );
    assert_eq!(vm(&src), "peek 2\ndel 2\nafter call\n");
}

#[test]
fn named_destructor_call_skips_the_whole_value_deinit() {
    // `h^.finish()` consumes the receiver through its named destructor: the
    // whole-value `__deinit__` must not re-run after the call, which ends
    // the receiver, while residual fields still get their ordinary
    // reverse-order destruction at the consumption point.
    let src = "struct Item(Movable):\n    var id: Int\n    def __init__(out self, id: Int):\n        self.id = id\n    def __init__(out self, *, deinit move: Self):\n        self.id = move.id\n    def __deinit__(deinit self):\n        print(\"drop item\", self.id)\n\nstruct Holder(Movable):\n    var item: Item\n    def __init__(out self, id: Int):\n        self.item = Item(id)\n    def __deinit__(deinit self):\n        print(\"drop holder\", self.item.id)\n    def finish(deinit self):\n        print(\"finish\", self.item.id)\n\ndef main():\n    var h = Holder(1)\n    h^.finish()\n    print(\"done\")\n";
    assert_eq!(vm(src), "finish 1\ndrop item 1\ndone\n");
}

#[test]
fn a_partly_built_self_dies_field_by_field() {
    // Each field of an initializer's `self` dies on its own until `self` is
    // built: at its store when nothing reads it, else where the call raises.
    let out = vm(include_str!(
        "../assets/ownership_ok/partly_built_self.mojo"
    ));
    assert_eq!(
        out,
        "stored\nbuilt 1 3\ndel 1\ndel 3\ndel 5\nraising\ncaught unread\ntake 8\ndel 8\nbuilt 10 9\ndel 10\ndel 9\nstored\ndel 2\ndel 3\ncaught risky\ndel 4\ndel 5\nraising\ncaught unread\ntake 8\ndel 8\ndel 9\ncaught risky\ndel 6\nfirst\nbuilt 7\ndel 7\ndel 1\ndel 0\nbuilt 11 12\ndel 11\ndel 12\ndel 13\ncaught risky\n"
    );
}

#[test]
fn a_discard_uses_its_place_and_takes_nothing() {
    // `_ = x^` stores nothing: `x` keeps its value and dies after its last
    // use, whole.
    let out = vm(include_str!("../assets/ownership_ok/discarded_places.mojo"));
    assert_eq!(
        out,
        "used 1\ndel 1\nwhole\ndel 2\ndel 3\nfields\ntake 4\ndel 4\nkept 6\ndel 6\ndel 5\ndel 8\nitem 7\nend 8\ndel 8\n"
    );
}

#[test]
fn arguments_die_before_locals_at_one_point() {
    // The latest argument dies first, then the latest local, a closure's
    // captures among them.
    let out = vm(include_str!(
        "../assets/ownership_ok/drop_order_arguments_first.mojo"
    ));
    assert_eq!(
        out,
        "show 1 2 3 4\ndel 2\ndel 1\ndel 4\ndel 3\nowned\ncaptured 7 5 8 6\ndel 6\ndel 5\ndel 8\ndel 7\ndone\ndel 10\ndel 9\ndel 11\nleave\nshow 12 13 11 11\ndel 13\ndel 12\ndel 11\n"
    );
}

#[test]
fn stored_span_iterator_keeps_the_span_alive() {
    let out = vm(
        "def main():\n    var xs: List[Int] = [1, 2, 3]\n    var sp = Span(xs)\n    var it = sp.__iter__()\n    print(it.__len__())\n    for y in it:\n        print(y)\n",
    );
    assert_eq!(out, "3\n1\n2\n3\n");
}

#[test]
fn module_scope_conditionally_moved_field_refill_rejected() {
    // Module scope has no drop walk, so a field moved out on some paths
    // cannot be refilled: no decided drop destroys the value the other
    // paths still hold. The pin rejects every file-scope statement.
    let src = "@fieldwise_init\nstruct Inner(Movable):\n    var id: Int\n    def __deinit__(deinit self):\n        print(\"del\", self.id)\n\n@fieldwise_init\nstruct Pair(Movable):\n    var a: Inner\n    var b: Inner\n\ndef take(var x: Inner):\n    print(\"took\", x.id)\n\ndef flag() -> Bool:\n    return True\n\nvar p = Pair(Inner(1), Inner(2))\nif flag():\n    take(p.b^)\np.b = Inner(3)\nprint(p.b.id)\n";
    let error = compile_error(src);
    assert!(
        error.contains("use of uninitialized value 'p.b'"),
        "{error}"
    );
}
