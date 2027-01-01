//! The emitter: each body it emits straight from the checked program
//! verifies in the program's module. The
//! frames are a top-level `def`'s, the module initializer's, a method's,
//! an initializer's whose `out self` is passed in memory or returned, and
//! a trait default's; the statements, bindings, `try` regions, and raises
//! over its leaf expressions; the places: `ref` declarations, reads and
//! writes through them, stores into field places, reference results,
//! transfers out of a reference parameter or a field, and the loans a copy
//! of a `ref` binding carries; member reads and their copies, functions
//! read as values, and parameters read through a value; and literals,
//! parameter constants, literal materializations, built-in operators,
//! `and`/`or`, scalar truthiness tests, and conditional expressions; and
//! direct calls, their operands and error regions, `copy=` constructions,
//! and `external_call`s; and `@implicit` conversions, of an owned, read,
//! borrowed, or materialized source, and the hidden slots temporaries take
//! where a reference to them is wanted; and the loans a construction's, a
//! view's, or a pointer's call result carries, and the anchor a
//! loan-carrying temporary argument takes; and a call's reference result,
//! read, written, stored through, returned, discarded, bound by a `ref`
//! declaration, projected, and passed or retained as an operand; and an
//! expression temporary projected in its storage or bound by a `ref`
//! declaration; and method calls and operator dunders, their receivers
//! read, lent, or passed by address, and the loans a view a method returns
//! carries; and calls through a trait bound, initializer witnesses, and
//! membership tests; and converting raises, a call's error and a `try`'s
//! re-raised one converted to the error type its context propagates; and
//! `for` loops, their iteration protocol's `__iter__` and `__next__` calls
//! and the binding of each element; and augmented assignments, their
//! in-place dunder called on the place, and subscript stores, plain and
//! augmented, through a getter's reference or a value getter and a setter;
//! and destructuring assignments, their elements borrowed or taken; and
//! comprehensions, their clauses, filters, and insertions; and the members
//! synthesized for a struct; and the functions lifted for a parameter's
//! default or a compile-time expression, and the `comptime` bindings and
//! displays a body reads; and the constructions displays and initializer
//! lists are, built where their consumer reads them; and the `VariadicPack` or `VariadicList` a
//! call or a subscript passes its callee's `*args`, borrowed or owned, a
//! tuple display's among them, and the packs a call unpacks into it; and
//! calls of a function value, named, a
//! field, or any other expression, through a `def(...)` bound included; and
//! a function inflated where it binds such a bound; and
//! the names a `match` case's unrun declarations alias to another slot; and
//! inline `__mlir_op`s, the assertions ahead of a folded builtin, and the
//! rebinds of a conditional type.
//!
//! The library's own bodies are checked the same way, every unit of the
//! `std` package ([`library_bodies_emit`]). A program's bodies over the
//! whole corpus are the corpus tests', whose compiles emit them.

mod module_ops;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use mojito::Compiler;
use mojito::checked::{
    CheckedNodeId, CheckedProgram, CheckedStmt, CheckedStmtId, CheckedStmtOp, EmittedArm,
    MatchEmission, NodeMap,
};
use mojito::checked_package::Package;
use mojito::checked_steps::StmtPart;
use mojito::checked_unit::LoweringUnit;
use mojito::compiler::{CompiledProgram, ImportedSource, ModuleStage};
use mojito::declaration::FunctionDeclaration;
use mojito::dialect::export::ordered_ops;
use mojito::dialect::import::STD_PACKAGE;
use mojito::dialect::kgen::constant::ParamConstantOp;
use mojito::dialect::kgen::declared_params::DeclaredParams;
use mojito::dialect::kgen::module::{
    ATTR_KEY_DEPENDENCIES, KgenModule, LinkDependenciesAttr, load_package,
};
use mojito::dialect::kgen::param::PayloadBinder;
use mojito::dialect::kgen::param_list::ParamList;
use mojito::dialect::kgen::pog::{DeclExtra, OptionalBinder};
use mojito::dialect::lit::type_decl_info::TypeDeclInfo;
use mojito::dialect::lit::var::RefLoadOp;
use mojito::dialect::location::{RegSpan, op_spans};
use mojito::dialect::mojito::memory::PointerConvertOp;
use mojito::dialect::pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use mojito::dialect::pliron::builtin::ops::ModuleOp;
use mojito::dialect::pliron::context::{Context, Ptr};
use mojito::dialect::pliron::linked_list::ContainsLinkedList;
use mojito::dialect::pliron::op::Op;
use mojito::dialect::pliron::operation::{Operation, verify_operation};
use mojito::dialect::pliron::printable::Printable;
use mojito::dialect::print::canonical_text;
use mojito::dialect::transforms::pre_elaboration::check_lit_pipeline;
use mojito::dialect::transforms::verify_parameters::verify_parameters;
use mojito::emission::emit_declared_program;
use mojito::emit::{
    BodyStep, EmitInput, OpenUnit, ProgramEmitter, Signatures, Suite, declare_signatures, emit_unit,
};

/// Probe programs: statements, branches, loops, and returns over `Bool`
/// literals and slot copies, and `comptime if`, `comptime assert`, and
/// `comptime for`.
const STATEMENTS: &str = "\
def empty():
    pass

def early():
    return

def declared():
    var x: Int
    pass

def ct_if[n: Int]():
    comptime if n > 1:
        pass
    elif n > 0:
        return
    else:
        pass
    comptime assert n >= 0, \"negative\"

def ct_for[*Ts: AnyType]():
    comptime for i in range(3):
        comptime if i == 1:
            continue
        pass

def flag(c: Bool):
    while c:
        if c:
            break
        else:
            continue

def main():
    empty()
    early()
    declared()
    ct_if[2]()
    ct_for[Int]()
    flag(False)
";

const BRANCHES: &str = "\
def spin():
    while True:
        break

def pick(c: Bool) -> Bool:
    if c:
        return c
    elif c:
        pass
    return c

def main():
    spin()
    _ = pick(True)
";

/// Members: methods, initializers whose `out self` is passed in memory
/// (`E`, `G`) or returned (`R`), a generic struct's member reading its
/// binder, a trait default, and the wrapper of it `U` inherits.
const MEMBERS: &str = "\
struct E(Copyable):
    def __init__(out self):
        pass

    def __deinit__(deinit self):
        pass

    def nothing(self):
        pass

    def same(self, c: Bool) -> Bool:
        if c:
            return c
        return c

    def flip(mut self, c: Bool) -> Bool:
        return c

    @staticmethod
    def s(c: Bool) -> Bool:
        return c

struct R(TrivialRegisterPassable):
    def __init__(out self):
        pass

    def __init__(out self, c: Bool):
        if c:
            return
        while c:
            break

    def __init__(out self, c: Bool, d: Bool):
        return R()

struct G[n: Int](Copyable):
    def __init__(out self):
        pass

    def m(self):
        comptime if Self.n > 1:
            pass

trait T:
    def name(self) -> Bool:
        return True

struct U(T):
    def __init__(out self):
        pass

def main():
    var e = E()
    e.nothing()
    _ = e.same(True)
    _ = e.flip(True)
    _ = E.s(True)
    _ = R()
    _ = R(True)
    _ = R(True, False)
    var g = G[2]()
    g.m()
    var u = U()
    _ = u.name()
";

/// Bindings: declarations, writes, discards, moves and forwards of whole
/// locals, reads and writes through reference parameters, named results
/// written by a binding, and `comptime` value bindings.
const BINDS: &str = "\
def out_bool(out x: Bool):
    x = True

def out_early(c: Bool, out x: Bool):
    if c:
        x = c
        return
    x = False

def binds(c: Bool):
    var x = c
    var y: Bool
    y = x
    x = y
    _ = x

def moves(var s: String):
    var t = s^
    var u = t
    u = t^
    _ = u^

def moves_back(var s: String):
    var t = s^
    s = t^

def references(mut a: Bool, ref b: String, s: String):
    var x = a
    var y = b
    a = x
    var z = s

def pointer_write[o: Origin](mut p: Pointer[Int, o]):
    p = p

def comptime_value[n: Int]():
    comptime b = True
    var y = b

def comptime_shadow():
    var b = False
    if b:
        comptime b = True
        var y = b

def main():
    _ = out_bool()
    _ = out_early(True)
    binds(True)
    moves(String(\"a\"))
    moves_back(String(\"b\"))
    var a = True
    var b = String(\"q\")
    var c = String(\"w\")
    references(a, b, c)
    var i = 5
    var q = Pointer(to=i)
    pointer_write(q)
    comptime_value[3]()
    comptime_shadow()
";

/// `try` regions and raises: handlers, `else`, and `finally`, raises out
/// of a body and a handler, the handler re-raising a `try`/`finally`'s
/// error, nested `try`s, loop exits out of parts, and a named result's
/// exits inside a part.
const TRIES: &str = "\
def caught() raises:
    try:
        pass
    except:
        pass

def finally_only():
    try:
        pass
    finally:
        pass

def raising(e: Error) raises:
    raise e

def rethrows(e: Error) raises:
    try:
        raise e
    except err:
        raise err

def branches(c: Bool, e: Error) raises:
    try:
        if c:
            raise e
    except err:
        if c:
            raise err

def reraises(c: Bool, e: Error) raises:
    try:
        raise e
    finally:
        pass

def nested(c: Bool, e: Error) raises:
    try:
        try:
            if c:
                raise e
        finally:
            pass
    except err:
        raise err

def loops(c: Bool, e: Error) raises:
    while c:
        try:
            break
        except:
            continue

def parts(c: Bool) raises:
    var x = c
    try:
        x = True
        if x:
            return
    except:
        x = False
    else:
        x = c
    finally:
        x = True

def result_beside(c: Bool, out x: Bool):
    x = c
    try:
        x = True
        if c:
            return
    finally:
        pass

def main() raises:
    caught()
    finally_only()
    raising(Error(\"a\"))
    rethrows(Error(\"b\"))
    branches(True, Error(\"c\"))
    reraises(True, Error(\"d\"))
    nested(True, Error(\"e\"))
    loops(False, Error(\"f\"))
    parts(True)
    _ = result_beside(True)
";

/// Places: `ref` declarations over names, fields, and other `ref`
/// bindings, reads and writes through them, stores into field places,
/// reference results, transfers out of a reference parameter and out of a
/// field, and the loans a copy of a `ref` binding carries.
const PLACES: &str = "\
struct I(Copyable):
    var b: Bool

    def __init__(out self, b: Bool):
        self.b = b

struct Init(Movable):
    var b: Bool
    var s: String

    def __init__(out self, b: Bool, var s: String):
        self.b = b
        self.s = s^

struct P(Copyable):
    var b: Bool
    var s: String
    var i: I

    def __init__(out self, b: Bool, var s: String):
        self.b = b
        self.s = s^
        self.i = I(b)

    def set(mut self, c: Bool):
        self.b = c

    def nest(mut self, c: Bool):
        self.i.b = c

    def b_ref(ref self) -> ref [self] Bool:
        return self.b

struct R(TrivialRegisterPassable):
    var b: Bool

    def __init__(out self, b: Bool):
        self.b = b

struct Q(Movable):
    var s: String

    def __init__(out self, var s: String):
        self.s = s^

def r(mut a: Bool):
    ref b = a
    b = True

def sv():
    var a = True
    ref b = a
    var c = b
    b = c
    ref d = b
    d = False

def rr():
    var a = True
    ref b = a
    ref c = b
    c = False
    var d = c

def fr(mut p: P):
    ref f = p.b
    f = True
    var g = f

def ro(a: Bool):
    ref b = a
    var c = b

def qset(mut p: P, c: Bool):
    ref q = p
    q.b = c

def get(ref p: P) -> ref [p] Bool:
    return p.b

def getn(ref p: P) -> ref [p] Bool:
    return p.i.b

def getp(ref p: P) -> ref [p] P:
    return p

def getb(ref p: P) -> ref [p] Bool:
    ref b = p.b
    return b

def take(mut q: Q, var s: String):
    var t = q.s^
    q.s = s^

def tr(mut a: String, var b: String):
    var x = a^
    a = b^

def sl(s: StringSlice):
    ref b = s
    var c = b

def main():
    var a = False
    r(a)
    sv()
    rr()
    var p = P(False, String(\"x\"))
    fr(p)
    ro(True)
    qset(p, True)
    p.set(True)
    p.nest(True)
    _ = get(p)
    _ = getn(p)
    _ = getp(p).b
    _ = getb(p)
    _ = p.b_ref()
    _ = Init(True, String(\"i\"))
    _ = R(True)
    var q = Q(String(\"q0\"))
    take(q, String(\"q1\"))
    var t = String(\"t0\")
    tr(t, String(\"t1\"))
    var u = String(\"u\")
    sl(StringSlice(u))
";

/// Literals and parameter constants: literal discards, closed and
/// symbolic parameter values read at run time, a copy of a `String`
/// parameter's, one bound to a `var`, and
/// `__is_run_in_comptime_interpreter`.
const LITERALS: &str = "\
def lits():
    _ = 1
    _ = \"s\"
    _ = None
    _ = 2.5

def pc_int[n: Int]() -> Int:
    return n

def pc_bool[b: Bool]() -> Bool:
    return b

def pc_dt[d: DType]() -> DType:
    return d

def cp[s: String]() -> String:
    return s

def cpi[n: Int]() -> Int:
    var k = n
    return k

def rt() -> Bool:
    return __is_run_in_comptime_interpreter

def main():
    lits()
    _ = pc_int[3]()
    _ = pc_bool[True]()
    _ = pc_dt[DType.int8]()
    _ = cp[\"a\"]()
    _ = cpi[1]()
    _ = rt()
";

/// Literal materializations: at a binding, a write, a `return`, a named
/// result, and a field store, at `Int`, `Float64`, a one-lane `SIMD`, and
/// a vector the literal splats to; and a constant stored into a field,
/// held in its call-result slot.
const MATERIALIZATIONS: &str = "\
struct H(Movable):
    var x: Int
    var b: Bool

    def __init__(out self):
        self.x = 1
        self.b = False

def mat() -> Int:
    var x: Int = 1
    x = 2
    return 3

def out_int(out x: Int):
    x = 1

def fl() -> Float64:
    var f: Float64 = 1
    return f

def i8():
    var s: SIMD[DType.int8, 1] = 3

def ones() -> SIMD[DType.float32, 4]:
    return 1

def main():
    _ = H()
    _ = mat()
    _ = out_int()
    _ = fl()
    i8()
    _ = ones()
";

/// Built-in operators, `and` and `or`, a scalar's truthiness test, and
/// conditional expressions: a register-passable result, one moved into a
/// result slot by each arm (a copy, or a transfer), and one a parameter
/// value selects.
const OPERATORS: &str = "\
struct M(Copyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v

    def __init__(out self, *, deinit move: Self):
        self.v = move.v

def ue(a: Bool, b: Bool) -> Bool:
    return a == b

def eqt(a: Bool) -> Bool:
    return a == True

def nb(c: Bool) -> Bool:
    return not c

def band(a: Bool, b: Bool) -> Bool:
    return a and b

def bor(a: Bool, b: Bool) -> Bool:
    return a or b

def truthy(x: Int) -> Bool:
    if x:
        return True
    return False

def not_truthy(x: Int) -> Bool:
    return not x

def tern(c: Bool, a: Int, b: Int) -> Int:
    return a if c else b

def tern_s(c: Bool, a: String, b: String) -> String:
    return a if c else b

def tern_ct[c: Bool](a: Int, b: Int) -> Int:
    return a if c else b

def pick(var a: M, var b: M, c: Bool) -> M:
    return a^ if c else b^

def main():
    _ = ue(True, False)
    _ = eqt(True)
    _ = nb(True)
    _ = band(True, False)
    _ = bor(True, False)
    _ = truthy(2)
    _ = not_truthy(2)
    _ = tern(True, 1, 2)
    _ = tern_s(True, String(\"a\"), String(\"b\"))
    _ = tern_ct[True](1, 2)
    _ = pick(M(1), M(2), True)
";

/// Method calls: a statement call, a value call on a register-passable
/// receiver, a `mut` receiver, a memory-only `read` receiver passed by
/// address, a call on a call's result, a member of a method call's
/// result, a field and a `ref` binding as receivers, a raising method,
/// and operator dunders: `-a` and `a + b` over `Int` and over a struct, a
/// reflected `1 + m`, a comparison, a chain, a call's result as an
/// operand, and a leading-dot argument.
const METHOD_CALLS: &str = "\
struct E(Copyable):
    var v: Int

    def __init__(out self):
        self.v = 0

    def nothing(self):
        pass

    def same(self, c: Bool) -> Bool:
        return c

    def flip(mut self, c: Bool) -> Bool:
        return c

    def get(self) -> Int:
        return self.v

    def boom(self) raises -> Int:
        raise Error(\"x\")

struct M(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __add__(self, other: M) -> M:
        return M(self.v + other.v)

    def __radd__(self, other: Int) -> M:
        return M(self.v + other)

    def __neg__(self) -> M:
        return M(-self.v)

struct Box(Copyable):
    var v: Int
    var s: String

    def __init__(out self, v: Int):
        self.v = v
        self.s = String(\"a\")

    def get(self) -> Int:
        return self.v

    def bump(mut self):
        pass

    def twice(mut self) -> Int:
        self.bump()
        return self.get()

    def inner_len(self) -> Int:
        return self.s.byte_length()

struct Outer(Copyable):
    var b: Box

    def __init__(out self):
        self.b = Box(1)

    def get_box(self) -> Box:
        return self.b.copy()

    def deep_mut(mut self):
        self.b.bump()

def stmt():
    var e = E()
    e.nothing()

def val() -> Bool:
    var e = E()
    return e.same(True)

def mutr() -> Bool:
    var e = E()
    return e.flip(True)

def strlen(s: String) -> Int:
    return s.byte_length()

def mk() -> E:
    return E()

def chain() -> Int:
    return mk().get()

def member_of_result() -> Int:
    return Outer().get_box().v

def field_recv(o: Outer) -> Int:
    return o.b.get()

def ref_recv() -> Int:
    var b = Box(1)
    ref r = b
    r.bump()
    return r.get()

def raising() raises -> Int:
    var e = E()
    return e.boom()

def neg(a: Int) -> Int:
    return -a

def add(a: Int, b: Int) -> Int:
    return a + b

def madd(a: M, b: M) -> M:
    return a + b

def mneg(a: M) -> M:
    return -a

def radd(m: M) -> M:
    return 1 + m

def cmp(a: Int, b: Int) -> Bool:
    return a < b

def chained_ops(a: Int, b: Int, c: Int) -> Int:
    return a * b + c

def result_operand(a: Int) -> Int:
    return add(a, 1) - 2

def str_add(a: String, b: String) -> String:
    return a + b

def is_i8(d: DType) -> Bool:
    return d == .int8

def main() raises:
    stmt()
    _ = val()
    _ = mutr()
    _ = strlen(String(\"a\"))
    _ = chain()
    _ = member_of_result()
    _ = field_recv(Outer())
    _ = ref_recv()
    _ = raising()
    _ = neg(1)
    _ = add(1, 2)
    _ = madd(M(1), M(2))
    _ = mneg(M(1))
    _ = radd(M(1))
    _ = cmp(1, 2)
    _ = chained_ops(1, 2, 3)
    _ = result_operand(1)
    _ = str_add(String(\"a\"), String(\"b\"))
    _ = is_i8(DType.int8)
    var b = Box(1)
    _ = b.twice()
    _ = b.inner_len()
    var o = Outer()
    o.deep_mut()
";

/// Member reads: a field read copied into a binding, of an `Int` and of
/// a `String`, which names `String.__copyinit__`; a field read returned
/// under a read, through `self`, in a `mut self` method, two steps deep,
/// and through a `ref` binding; and a pointer's `_mlir_value`.
const MEMBER_READS: &str = "\
@fieldwise_init
struct Q(Copyable):
    var x: Int
    var b: Bool

@fieldwise_init
struct P(Copyable):
    var x: Int
    var s: String
    var b: Bool
    var q: Q

    def get_b(self) -> Bool:
        return self.b

    def read_mut(mut self) -> Int:
        var c = self.x
        return c

def copy_int(p: P) -> Int:
    var c = p.x
    return c

def copy_str(p: P) -> String:
    var c = p.s
    return c

def read_bool(p: P) -> Bool:
    return p.b

def chain(p: P) -> Int:
    var c = p.q.x
    return c

def through_ref(p: P) -> Int:
    ref r = p
    var c = r.x
    return c

def addr[o: Origin](p: Pointer[Int, o]) -> Bool:
    var address = p._mlir_value
    return True

@fieldwise_init
struct Inner(ImplicitlyCopyable, Movable):
    var a: Int
    var b: Bool

@fieldwise_init
struct Outer(ImplicitlyCopyable, Movable):
    var inner: Inner
    var scale: Float64

    def total(self) -> Float64:
        if self.inner.b:
            return Float64(self.inner.a) * self.scale
        return self.scale

    def flag(self) -> Bool:
        return self.inner.b

def main():
    var p = P(1, String(\"a\"), True, Q(2, False))
    _ = copy_int(p)
    _ = copy_str(p)
    _ = read_bool(p)
    _ = chain(p)
    _ = through_ref(p)
    _ = p.get_b()
    _ = p.read_mut()
    var x = 5
    _ = addr(Pointer(to=x))
    var o = Outer(Inner(6, True), 2.5)
    _ = o.total()
    _ = o.flag()
";

/// Calls of function values: a parameter's, raising and discarded; a
/// `def(...)` bound's, through a `ref` and a `mut` parameter, a field, a
/// field of a field, and a field of a `ref` parameter; and a lambda invoked
/// where it stands.
const CALLED_VALUES: &str = "\
struct H[F: def(Int) -> Int](Movable):
    var f: Self.F

    def __init__(out self, var f: Self.F):
        self.f = f^

    def go(self) -> Int:
        return self.f(3)

    def nested(self) -> Int:
        return self.f(self.f(3))

struct Outer[F: def(Int) -> Int](Movable):
    var h: H[Self.F]

    def __init__(out self, var h: H[Self.F]):
        self.h = h^

    def go(self) -> Int:
        return self.h.f(5)

def field_of_ref[F: def(Int) -> Int](ref h: H[F]) -> Int:
    return h.f(3)

def by_ref[F: def(Int) -> Int](ref f: F) -> Int:
    return f(3)

def by_mut[F: def(Int) -> Int](mut f: F) -> Int:
    return f(3)

def raises_through(f: def(Int) raises thin -> Int) raises -> Int:
    return f(f(1))

def statement(f: def(Int) thin -> Int):
    f(1)
    _ = f(2)

def lambda_here() -> Int:
    return (lambda (x: Int) -> Int: x + 2)(3)

def main():
    pass
";

/// Functions read as values: a function specialized by a bracket, a
/// static member, a module function's name assigned and reassigned, and
/// a static member of a parametric struct, one of them called.
const CALLABLES: &str = "\
@fieldwise_init
struct P(Copyable):
    var x: Int

    @staticmethod
    def st(a: Bool) -> Bool:
        return a

struct G[T: Copyable]:
    @staticmethod
    def st(x: Int) -> Int:
        return x

def cpi[n: Int](a: Bool) -> Bool:
    return a

def one() -> Int:
    return 1

def two() -> Int:
    return 2

def fname() -> Bool:
    var f = cpi[2]
    return True

def stm() -> Bool:
    var f = P.st
    return True

def names(c: Bool) -> Bool:
    var f = one
    if c:
        f = two
    return c

def pst() -> Bool:
    var f = G[Int].st
    return True

def call_value() -> Bool:
    var f = P.st
    return f(True)

def main():
    _ = fname()
    _ = stm()
    _ = names(True)
    _ = pst()
    _ = call_value()
";

/// Direct calls: operands read in place at the call's setup, materialized
/// literals, a temporary in its call-result slot read by address, a
/// forwarded transfer, results bound, discarded, returned, and stored into
/// a field, and a `mut` parameter passed on.
const CALLS: &str = "\
@fieldwise_init
struct P(Copyable):
    var a: Bool

struct Shelf(Movable):
    var items: List[Int]

    def __init__(out self):
        self.items = List[Int]()

def gi(a: Int, b: Int) -> Int:
    return a

def mk(c: Bool) -> P:
    return P(c)

def rd(p: P) -> Bool:
    return True

def own(var s: String):
    pass

def bump(mut x: Int):
    x += 1

def ints(x: Int):
    var y = gi(x, 3)
    _ = y

def nested(c: Bool):
    var b = rd(mk(c))
    _ = b

def tr(var s: String):
    own(s^)

def stmt(c: Bool):
    _ = mk(c)
    rd(mk(c))

def ret(c: Bool) -> P:
    return mk(c)

def bump_twice(mut x: Int):
    bump(x)
    bump(x)

def main():
    ints(1)
    nested(True)
    tr(String(\"a\"))
    stmt(True)
    _ = ret(True)
    var n = 1
    bump_twice(n)
    _ = Shelf()
";

/// Raising calls and their error regions, a constant held in its
/// call-result slot, and a `mut` argument.
const RAISES: &str = "\
def g(a: Bool, b: Bool) -> Bool:
    return a

def h(a: Bool) raises -> Bool:
    if a:
        raise Error(\"x\")
    return a

def k(mut a: Bool):
    a = True

def main() raises:
    var c = g(True, False)
    g(c, c)
    var d = h(c)
    k(c)
    _ = d
";

/// `copy=` constructions: a struct's fieldwise copy, and the call of the
/// copy initializer a generic struct declares.
const COPIES: &str = "\
struct W(Copyable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

@fieldwise_init
struct P(Copyable):
    var a: Bool

struct Box[T: ImplicitlyCopyable & Deinitable](ImplicitlyCopyable):
    var v: Self.T

    def __init__(out self, v: Self.T):
        self.v = v

def make(c: Bool) -> P:
    return P(c)

def main():
    var w = W(1)
    var v = w.copy()
    var p = make(True)
    var b = Box[Int](1)
    var c = b.copy()
    _ = v.x
";

/// `@implicit` conversions: an owned source's constructor call, as a
/// value (`String`, `Float64`, `Optional`) and as an operand; a source the
/// constructor reads by address (`Box.wrap`); a view constructor's
/// borrowed place, through a reference parameter and from a `read` one,
/// and a view read by address from its loan-holding call-result slot
/// (`read_only`); a materialized source (`name_of`); and temporaries
/// passed by address: a literal in a `$mat_r` slot (`shown`), a
/// compile-time value in its owner's slot (`name`), and a transfer bound
/// to a `read` (`used_after`).
const CONVERSIONS: &str = "\
from std.reflection.type_info import _unqualified_type_name

struct Wrapper[T: ImplicitlyCopyable & Deinitable]:
    var tag: Int

    @implicit
    def __init__(out self, value: Self.T):
        self.tag = 2

@fieldwise_init
struct Box[T: ImplicitlyCopyable & Deinitable]:
    var item: Self.T

    def wrap(self) -> Int:
        var w: Wrapper[Self.T] = self.item
        return w.tag

struct W:
    var b: Bool

    @implicit
    def __init__[m: Bool, //, o: Origin[mut=m]](out self, ref[o] x: Int):
        self.b = m

def take(w: W):
    pass

def read_only(a: Int):
    take(a)

def span_mut[m: Bool, //, o: Origin[mut=m]](s: Span[Byte, o]) -> Bool:
    return s.mut

def from_mut(mut xs: List[Byte]) -> Bool:
    return span_mut(xs)

def from_read(xs: List[Byte]) -> Bool:
    return span_mut(xs)

def owned_string():
    var s: String = \"a\"
    _ = s

def owned_float():
    var x: Float64 = 2.0
    _ = x

def owned_none():
    var o: Optional[String] = None
    _ = o

def keep(var s: String):
    pass

def converted_argument():
    keep(\"k\")

def show[T: AnyType](x: T):
    pass

def shown():
    show(1)

def name_of[T: Movable & Deinitable](var x: T) -> String:
    return _unqualified_type_name[T]()

def name[s: StaticString]() -> String:
    return String(s)

@fieldwise_init
struct A(Movable):
    var v: Int

def consume(a: A):
    pass

def used_after():
    var a = A(1)
    consume(a^)

def main():
    var b = Box[Int](3)
    print(b.wrap())
    read_only(1)
    var xs = List[Byte]()
    xs.append(1)
    print(from_mut(xs), from_read(xs))
    owned_string()
    owned_float()
    owned_none()
    converted_argument()
    shown()
    print(name_of(1), name[\"x\"]())
    used_after()
";

/// The references an accessor and a method return: a `ref` binding of an
/// accessor's (`te`), a pointer's pointee read at its consumer's setup, a
/// shared alias of the pointer's storage (`pointee`), and a static method
/// binding a `ref` argument its result type's origin names (`lent`).
const ACCESSOR_REFERENCES: &str = "\
@fieldwise_init
struct Box(Copyable):
    var n: Int


def take(b: Box) -> Int:
    return b.n


def ptr(ref x: Box) -> Pointer[Box, origin_of(x)]:
    return Pointer(to=x)


def pointee() -> Int:
    var x = Box(1)
    var p = ptr(x)
    return take(p[])


struct V[o: ImmOrigin](Copyable):
    var p: Pointer[Int, Self.o]

    def __init__(out self, ref[Self.o] x: Int):
        self.p = Pointer(to=x)

    @staticmethod
    def of(ref[Self.o] x: Int) -> Self:
        return Self(x)


def lent() -> Int:
    var a = 5
    var v = V[origin_of(a)].of(a)
    return v.p[]


def te(t: Tuple[Bool, Bool]):
    ref e = t[0]
    var c = e


def main():
    te((True, False))
    print(pointee())
    print(lent())
";

/// An `external_call`.
/// Direct calls returning a reference, and every use of their result: a
/// value read and its copy, a member read below it, a store through it, a
/// `ref` binding of it or of a field below it, a write through that
/// binding, a `return` of it or of a place below it, a discard, and a call
/// operand by value, by address, retained, read at the call's setup after
/// a sibling's read, and passed to another reference-returning call.
const CALL_REFERENCES: &str = "\
@fieldwise_init
struct W(Copyable, Movable):
    var t: Int
    var u: Int

@fieldwise_init
struct H(Copyable, Movable):
    var x: Int

def inner(ref w: W) -> ref[w] W:
    return w

def bump(ref a: Int) -> ref[origin_of(a)] Int:
    return a

def sbump(ref s: String) -> ref[origin_of(s)] String:
    return s

def outer(ref w: W) -> ref[w.t] Int:
    return inner(w).t

def fwd(ref a: Int) -> ref[origin_of(a)] Int:
    return bump(a)

def copy_rr() -> Int:
    var a = 1
    var c = bump(a)
    return c

def write_rr() -> Int:
    var a = 1
    var x = 0
    x = bump(a)
    return x

def store_rr():
    var a = 1
    bump(a) = 3

def eval_rr():
    var a = 1
    _ = bump(a)

def stmt_rr():
    var a = 1
    bump(a)

def ref_rr() -> Int:
    var a = 1
    ref r = bump(a)
    r = 4
    return a

def nested_rr() -> Int:
    var a = 1
    ref r = bump(bump(a))
    return r

def field_rr() -> Int:
    var w = W(1, 2)
    var c = inner(w).u
    return c

def ref_field() -> Int:
    var w = W(1, 2)
    ref t = inner(w).t
    return t

def take(x: Int) -> Int:
    return x

def show(x: W) -> Int:
    return x.t

def setint(mut x: Int):
    x = 9

def two(x: Int, y: Int) -> Int:
    return x

def by_value() -> Int:
    var a = 1
    return take(bump(a))

def arg_rr() -> Int:
    var w = W(1, 2)
    return show(inner(w))

def mut_arg_rr():
    var a = 1
    setint(bump(a))

def setup_rr() -> Int:
    var a = 1
    var x = 2
    return two(bump(a), x)

def setup_after() -> Int:
    var a = 1
    var x = 2
    return two(x, bump(a))

def cons_rr() -> Int:
    var a = 1
    var h = H(bump(a))
    return h.x

def scopy() -> String:
    var s = String(\"a\")
    var c = sbump(s)
    return c^

def sstore():
    var s = String(\"a\")
    sbump(s) = String(\"b\")

def swrite():
    var s = String(\"a\")
    ref r = sbump(s)
    r = String(\"b\")

def main():
    var w = W(1, 2)
    _ = outer(w)
    var a = 1
    _ = fwd(a)
    _ = copy_rr()
    _ = write_rr()
    store_rr()
    eval_rr()
    stmt_rr()
    _ = ref_rr()
    _ = nested_rr()
    _ = field_rr()
    _ = ref_field()
    _ = by_value()
    _ = arg_rr()
    mut_arg_rr()
    _ = setup_rr()
    _ = setup_after()
    _ = cons_rr()
    _ = scopy()
    sstore()
    swrite()
";

const EXTERNAL_CALLS: &str = "\
from std.ffi import external_call, c_int

def ext():
    _ = external_call[\"close\", c_int](c_int(-1))

def main():
    ext()
";

/// Parameters read through a value: a string literal's `value`, a SIMD
/// value's known and symbolic `dtype`.
const PARAMETER_READS: &str = "\
def name() -> __mlir_type.`!kgen.string`:
    return \"abc\".value

def dt(s: Int32) -> DType:
    return s.dtype

def dt_sym[d: DType](s: SIMD[d, 1]) -> DType:
    return s.dtype

def main():
    _ = name()
    _ = dt(Int32(1))
    _ = dt_sym(Int8(1))
";

/// The loans a call result carries: a construction whose type names
/// places no argument lends (`type_only`), a view constructor's
/// (`view_of`), a view-returning call's (`bound`), and an origin-bearing
/// pointer's (`held`); and the anchor a loan-carrying temporary argument
/// takes, in its call-result slot when it returns through memory
/// (`mem_anchor`), else in an `$arg_loan_r` slot kept alive past its
/// statement, binding, store, condition, or arm consuming it
/// (`reg_anchor`, `stmt_anchor`, `bind_anchor`, `store_anchor`,
/// `cond_anchor`, `elif_anchor`, `arm_anchor`, and `and_anchor`), passed
/// by its reference to a generic `read` (`addr_anchor`).
const CALL_LOANS: &str = "\
struct D(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

struct T[o: Origin](Movable):
    var k: Int

    def __init__(out self, k: Int):
        self.k = k

def type_only() -> Int:
    var a = D(1)
    var b = D(2)
    var t = T[origin_of(a, b)](7)
    return t.k

def view_of(s: String):
    var v = StringSpan(s)
    _ = v

def get[o: Origin](ref [o] x: Int) -> Pointer[Int, o]:
    return Pointer(to=x)

def read_through(p: Pointer[Int, _]) -> Int:
    return p[]

def held() -> Int:
    var n = 4
    var p = get(n)
    return read_through(p)

@fieldwise_init
struct V[o: ImmOrigin](TrivialRegisterPassable):
    var p: Pointer[Int, Self.o]

@fieldwise_init
struct W[o: ImmOrigin](Copyable):
    var p: Pointer[Int, Self.o]

def view(ref x: Int) -> V[ImmOrigin(origin_of(x))]:
    return V[ImmOrigin(origin_of(x))](Pointer(to=x))

def wview(ref x: Int) -> W[ImmOrigin(origin_of(x))]:
    return W[ImmOrigin(origin_of(x))](Pointer(to=x))

def use(v: V) -> Int:
    return v.p[]

def wuse(w: W) -> Int:
    return w.p[]

def bound() -> Int:
    var n = 3
    var v = view(n)
    return use(v)

def reg_anchor() -> Int:
    var n = 1
    return use(view(n))

def mem_anchor() -> Int:
    var n = 2
    return wuse(wview(n))

def stmt_anchor():
    var n = 5
    _ = use(view(n))

def bind_anchor() -> Int:
    var n = 6
    var r = use(view(n))
    return r

def positive(v: V) -> Bool:
    return True

def cond_anchor() -> Int:
    var n = 7
    if positive(view(n)):
        return 1
    return 0

def show[T: AnyType](x: T):
    pass

def addr_anchor():
    var n = 8
    show(view(n))

def arm_anchor(c: Bool) -> Int:
    var n = 9
    return use(view(n)) if c else 0

def and_anchor(c: Bool) -> Bool:
    var n = 10
    return c and positive(view(n))

@fieldwise_init
struct H(Copyable):
    var x: Int

def store_anchor() -> Int:
    var n = 11
    var h = H(0)
    h.x = use(view(n))
    return h.x

def elif_anchor(c: Bool) -> Int:
    var n = 12
    if c:
        return 0
    elif positive(view(n)):
        return 1
    return 2

def main():
    _ = type_only()
    view_of(String(\"a\"))
    _ = held()
    _ = bound()
    _ = reg_anchor()
    _ = mem_anchor()
    stmt_anchor()
    _ = bind_anchor()
    _ = cond_anchor()
    addr_anchor()
    _ = arm_anchor(True)
    _ = and_anchor(True)
    _ = store_anchor()
    _ = elif_anchor(False)
";

/// Call operands whose place a reference reaches: a place through a
/// `ref` binding over a local or a parameter, read by address
/// (`local_read`, `read_ref`), retained (`local_retain`), borrowed by a
/// view conversion (`borrow_ref`, `borrow_local`), or copied
/// (`copy_ref`); a whole `mut` parameter read by a conversion
/// (`read_param`) or copied (`copy_param`); and the reference a `ref`
/// binding of a call's reference result holds, read by address
/// (`result_read`), retained (`result_retain`), borrowed (`borrow_result`),
/// converted (`read_result`), or copied by address (`copy_result`) or by
/// value (`copy_result_int`).
const REFERENCE_OPERANDS: &str = "\
@fieldwise_init
struct Box(Copyable):
    var items: List[Int]
    var bytes: List[Byte]
    var name: String


@fieldwise_init
struct P(Copyable):
    var s: String


@fieldwise_init
struct N(Copyable):
    var n: Int


def get(ref b: Box) -> ref[b] List[Int]:
    return b.items


def bytes_of(ref b: Box) -> ref[b] List[Byte]:
    return b.bytes


def name_of(ref b: Box) -> ref[b] String:
    return b.name


def p_of(ref p: P) -> ref[p] P:
    return p


def int_of(ref q: N) -> ref[q] Int:
    return q.n


def push(mut l: List[Int]):
    l.append(1)


def span_mut[m: Bool, //, o: Origin[mut=m]](s: Span[Byte, o]) -> Bool:
    return s.mut


struct Wrapper[T: ImplicitlyCopyable & Deinitable]:
    var tag: Int

    @implicit
    def __init__(out self, value: Self.T):
        self.tag = 2


def wrapped(w: Wrapper[String]) -> Int:
    return w.tag


def local_read() -> Int:
    var l = List[Int]()
    ref h = l
    return len(h)


def local_retain() -> Int:
    var l = List[Int]()
    ref h = l
    push(h)
    return len(l)


def result_read(mut b: Box) -> Int:
    ref h = get(b)
    return len(h)


def result_retain(mut b: Box):
    ref h = get(b)
    push(h)


def borrow_ref(mut xs: List[Byte]) -> Bool:
    ref h = xs
    return span_mut(h)


def borrow_local() -> Bool:
    var xs = List[Byte]()
    ref h = xs
    return span_mut(h)


def borrow_result(mut b: Box) -> Bool:
    ref h = bytes_of(b)
    return span_mut(h)


def read_ref(s: String) -> Int:
    ref h = s
    return wrapped(h)


def read_param(mut s: String) -> Int:
    return wrapped(s)


def read_result(mut b: Box) -> Int:
    ref h = name_of(b)
    return wrapped(h)


def copy_ref(p: P) -> String:
    ref h = p
    var c = P(copy=h)
    return c.s


def copy_param(mut p: P) -> String:
    var c = P(copy=p)
    return c.s


def copy_result(mut p: P) -> String:
    ref h = p_of(p)
    var c = P(copy=h)
    return c.s


def copy_result_int(mut q: N) -> Int:
    ref h = int_of(q)
    var c = Int(copy=h)
    return c


def main():
    var b = Box([7], List[Byte](), String(\"a\"))
    print(local_read(), local_retain(), result_read(b))
    result_retain(b)
    print(len(b.items))
    var xs = List[Byte]()
    print(borrow_ref(xs), borrow_local(), borrow_result(b))
    var s = String(\"a\")
    print(read_ref(s), read_param(s), read_result(b))
    var p = P(String(\"z\"))
    var q = N(7)
    print(copy_ref(p), copy_param(p), copy_result(p), copy_result_int(q))
";

/// Probe programs: a field chain over an owned expression temporary,
/// read out of its call-result slot (`field`, `str_field`, `nested_call`,
/// `arg_field`), a `$mat_r` slot (`reg`, `nested`), or a conditional
/// expression's (`ife`) or its own result slot (`ifs`, `ifs2`); and a `ref`
/// binding of a temporary the check materialized (`m`, `rl`, `rp`, `pcr`,
/// `rv`).
const TEMPORARIES: &str = "\
@fieldwise_init
struct P(Copyable):
    var x: Int


@fieldwise_init
struct S(Copyable, Movable):
    var s: String
    var n: Int


@fieldwise_init
struct Q(Copyable):
    var x: Int
    var s: String


@fieldwise_init
struct R(ImplicitlyCopyable, RegisterPassable):
    var x: Int

    def __deinit__(deinit self):
        print(\"del\", self.x)


@fieldwise_init
struct W(ImplicitlyCopyable, RegisterPassable):
    var r: R

    def __deinit__(deinit self):
        print(\"wdel\", self.r.x)


@fieldwise_init
struct Color(Copyable, ImplicitlyCopyable):
    var v: Int
    comptime RED = Color(1)


@fieldwise_init
struct Pair(Copyable):
    var a: Int
    var b: Int


def make() -> P:
    return P(1)


def mk_s() -> S:
    return S(String(\"a\"), 2)


def make_list() -> List[Int]:
    var xs = List[Int]()
    return xs^


def mk(a: Int) -> Pair:
    return Pair(a, a + 1)


def field() -> Int:
    var c = make().x
    return c


def str_field() -> String:
    var t = mk_s().s
    return t


def reg() -> Int:
    var y = R(9).x
    return y


def nested() -> Int:
    var y = W(R(10)).r.x
    return y


def ife(c: Bool) -> Int:
    var z = (R(3) if c else R(4)).x
    return z


def ifs(c: Bool) -> Int:
    var z = (Q(1, String(\"a\")) if c else Q(2, String(\"b\"))).x
    return z


def ifs2(c: Bool) -> String:
    var z = (Q(1, String(\"a\")) if c else Q(2, String(\"b\"))).s
    return z


def nested_call() -> Int:
    var t = mk(mk(1).b).a
    return t


def arg_field(a: Int) -> Int:
    return mk(mk(a).a).b


def m():
    ref b = True
    var c = b


def rl():
    ref x = make_list()
    var y = len(x)


def rp():
    ref p = make()
    var y = p.x


def pcr() -> Int:
    ref c = Color.RED
    var v = c.v
    return v


def rv(l: List[Int]) -> Int:
    ref sp = Span(l)
    var n = len(sp)
    return n


def main():
    _ = field()
    _ = str_field()
    _ = reg()
    _ = nested()
    _ = ife(True)
    _ = ifs(True)
    _ = ifs2(False)
    _ = nested_call()
    _ = arg_field(2)
    m()
    rl()
    rp()
    _ = pcr()
    var l = List[Int]()
    l.append(1)
    _ = rv(l)
";

/// Every construct that holds a suite, nested in others, with what a suite
/// nobody builds holds: dead code, an arm no instance takes, a covered case.
const SUITES: &str = "\
enum Side:
    case left
    case right
    case top

@fieldwise_init
struct AErr(Copyable, Movable):
    var code: Int

@fieldwise_init
struct BErr(Copyable, Movable):
    var code: Int

struct Ctx:
    def __init__(out self):
        pass

    def __enter__(self) -> Int:
        return 1

    def __exit__(self):
        pass

def fails(k: Int) raises AErr:
    if k == 1:
        raise AErr(k)

def breaks(k: Int) raises BErr:
    if k == 2:
        raise BErr(k)

def apply[F: def(Int) -> Int](f: F, n: Int) -> Int:
    return f(n)

def loops(n: Int, t: Tuple[Int, Int]) -> Int:
    var total = 0
    var k = n
    while k > 0:
        k -= 1
        if k == 3:
            continue
        elif k == 7:
            break
        elif k > 9:
            total += 1
        else:
            total += 2
        for i in range(k):
            def add(x: Int) {imm total} -> Int:
                return x + total

            total += apply(add, i)
            if case (1, m) = t:
                total += m
            elif i == 2:
                continue
            elif case (a, 4) = t:
                total += a
                break
            else:
                total -= 1
        else:
            total += 5
    else:
        total += 7
    while case (2, m) = t:
        total += m
        break
    else:
        total += 1
    return total

def guards(t: Tuple[Int, Int], k: Int) -> Int:
    guard k > 2 else:
        return 0
    guard case (x, 1) = t else:
        if k == 4:
            return 1
        return 2
    return x + k
    for i in range(k):
        _ = i

def forwards(k: Int) -> Int:
    var seen = 0
    try:
        try:
            fails(k)
            breaks(k)
            for i in range(k):
                try:
                    fails(i)
                except:
                    seen += 1
                    continue
        finally:
            if k > 1:
                seen += 1
    except AErr as a:
        seen += a.code
    except BErr as b:
        while seen < b.code:
            seen += 1
    else:
        with Ctx() as c:
            seen += c
    finally:
        seen += 1
    return seen

def matches(s: Side, x: Int, t: Tuple[Int, Int]) -> Int:
    var n = 0
    match s:
        case .left:
            for i in range(x):
                n += i
        case .right | .top:
            match x:
                case 1 | 2:
                    n += 1
                case y if y > 4:
                    if y == 5:
                        return y
                    n += y
                case _:
                    n += 2
        case .left:
            n += 9
    match t:
        case (1, 2):
            n += 1
        case (1, b):
            n += b
        case (a, 2) if a > 3:
            n += a
        case (a, b):
            n += a + b
    match x:
        case y if y > 3:
            while n > y:
                n -= 1
    match x:
        case z:
            n += z
    match n:
        case 2:
            n += 1
        case 1:
            if x > 1:
                n += 2
    return n

def compiled[n: Int](k: Int) -> Int:
    var total = 0
    comptime if n == 1:
        def one(x: Int) {imm k} -> Int:
            return x + k

        total += apply(one, 1)
    elif n == 2:
        if k > 1:
            total += 2
    else:
        total += 3
    comptime if 2 < 1:
        def untaken(x: Int) {imm k} -> Int:
            return x - k

        total += apply(untaken, 1)
    comptime for i in range(3):
        def each(x: Int) {imm k} -> Int:
            return x * k + i

        comptime if i == 1:
            continue
        for j in range(i):
            total += apply(each, j)
    comptime match n:
        case 1:
            total += 1
        case 2:
            while total > 8:
                total -= 1
        case m:
            total += m
    return total

struct Holder:
    var n: Int

    def __init__(out self, n: Int):
        if n > 3:
            self.n = n
        else:
            self.n = 3

    def total(self, k: Int) -> Int:
        var pairs = [x * y for x in range(k) if x > 1 for y in range(self.n)]
        var total = 0
        for pair in pairs:
            total += pair
        return total

def main():
    for k in range(4):
        print(loops(k * 4, (k, 4)), guards((k, 1), k + 1), forwards(k))
        print(matches(Side.right, k, (k, 2)), compiled[1](k), compiled[3](k))
    print(Holder(2).total(4))
";

/// A body's emission stands still between any two of its steps: the bodies of a
/// program come to one module whether each is emitted whole or all are open at
/// once, a step of each in turn.
#[test]
fn a_body_suspended_after_each_step_emits_the_same_text() {
    let (mut ctx, checked) = checked_suites();
    let whole = {
        let signatures = declared_signatures(&mut ctx, &checked);
        let emitted = emit_declared_program(&mut ctx, &checked, signatures, &|_| None)
            .unwrap_or_else(|errors| panic!("{errors:?}"));
        canonical_text(&ctx, emitted.module).expect("the module prints")
    };
    let mut rounds = 0;
    let in_turn = emitted_by_steps(&mut ctx, &checked, |ctx, emitter, units| {
        loop {
            let taken = (units.iter_mut())
                .map(|unit| emitter.advance(ctx, checked.body(), unit))
                .filter(|taken| *taken)
                .count();
            if taken == 0 {
                break;
            }
            rounds += 1;
        }
    });
    assert!(rounds > 20, "the bodies took turns {rounds} times");
    same_lines(&in_turn, &whole);
}

/// A step reads the parts of its statement taken before it, and no later one: a
/// statement opens before any is checked, and a suite is entered before its
/// statements are. The conditions of a `comptime if` are all read as it opens,
/// as upstream reads them. A `match` still reads the commands of a cluster's
/// cases ahead (R3884).
#[test]
fn a_step_reads_only_the_parts_taken() {
    let (mut ctx, checked) = checked_suites();
    let mut steps = Vec::new();
    let whole = emitted_by_steps(&mut ctx, &checked, |ctx, emitter, units| {
        for unit in units {
            while let Some(step) = unit.next_step() {
                steps.push(step);
                emitter.advance(ctx, checked.body(), unit);
            }
        }
    });
    let suites = suites_by_statement(&steps);
    let mut hidden = 0;
    let partial = emitted_by_steps(&mut ctx, &checked, |ctx, emitter, units| {
        for unit in units {
            while let Some(step) = unit.next_step() {
                let taken = match step {
                    BodyStep::Open(id) => Some((id, 0)),
                    BodyStep::Enter(id, suite) => {
                        let at = suites[&id].iter().position(|(found, _)| *found == suite);
                        Some((id, at.expect("the suite is a step") + 1))
                    }
                    _ => None,
                };
                let mut tables = Arc::clone(checked.tables());
                if let Some((id, taken)) = taken {
                    let node = &mut Arc::make_mut(&mut tables).statements[id.0 as usize];
                    hidden += hide_later_parts(node, &suites[&id], taken);
                }
                emitter.advance(ctx, checked.body().over(&tables), unit);
            }
        }
    });
    assert!(hidden > 100, "{hidden} parts were hidden");
    same_lines(&partial, &whole);
}

#[test]
fn emits_frames_and_bare_returns() {
    emits(STATEMENTS, &["empty", "early", "__toplevel__"]);
}

#[test]
fn values_are_located_at_their_source() {
    let source = "def main(y: Int) -> Int:\n    return y + 100\n";
    locates::<ParamConstantOp>(source, &[("100", None)]);
    locates::<RefLoadOp>(source, &[("y", Some(0))]);
}

#[test]
fn a_dead_nested_def_is_not_declared() {
    let program = |body: &str| {
        format!("def f(c: Bool) -> Int:\n{body}    return 2\n\ndef main():\n    print(f(True))\n")
    };
    let nested = "        def g() -> Int:\n            return 41\n        print(g())\n";
    let declares = |source: &str| {
        compile(source)
            .declarations()
            .functions
            .iter()
            .any(|declared| declared.declaration.lowered_name.contains("f$g"))
    };
    assert!(!declares(&program(&format!(
        "    if c:\n        return 1\n{nested}"
    ))));
    assert!(declares(&program(&format!("    if c:\n{nested}"))));
}

/// What a body nests is declared before any body is lowered, as upstream
/// declares a closure's storage before it emits its body: each nested
/// `def` and lambda, a capturing one's storage with its members and
/// `__call__`, over the storage's own parameters, and the functions its
/// defaults and compile-time expressions lift, with the lambdas in them.
#[test]
fn a_program_declares_what_its_bodies_nest_before_lowering_any() {
    let compiled = compile(
        r"
def twice(x: Int) -> Int:
    return x * 2

def outer[n: Int](k: Int) -> Int:
    comptime c = (lambda (x: Int) -> Int: x + n)(4)

    def plain(x: Int = twice(n)) -> Int:
        return x + n

    def cap(x: Int = twice(n)) {var k} -> Int:
        def inner(y: Int) -> Int:
            return y + n

        return inner(x) + k

    return plain() + cap() + c

def main():
    print(outer[4](5))
",
    );
    let (ctx, module) = compiled
        .module_at(ModuleStage::Lifetimes)
        .expect("the module is not taken");
    let declarations = compiled.declarations();
    for name in module_ops::names(&ctx, module) {
        assert!(
            name == "__toplevel__" || declarations.function(&name).is_some(),
            "`{name}` is emitted undeclared"
        );
    }
    let storage = declarations
        .structure("outer$cap$__storage")
        .expect("the closure's storage is declared");
    let members: Vec<&str> = storage
        .members
        .iter()
        .map(|entry| entry.member.as_str())
        .collect();
    assert_eq!(members, ["__call__"]);
    // Everything lifted under the storage names the storage's parameter, and
    // everything else the enclosing declaration's.
    let first = |list| {
        let list = ParamList::held(&ctx, list);
        list.params(&ctx).params()[0].param_id()
    };
    let binder = |name: &str| {
        let types = declarations.function_types(&ctx, name).unwrap();
        first(types.expect("the function declares").param_list)
    };
    let types = declarations.struct_types(&ctx, "outer$cap$__storage");
    let own = first(types.unwrap().unwrap().param_list);
    assert_ne!(own, binder("outer"));
    assert_eq!(binder("$default$outer$cap$__storage.cap$x"), own);
    assert_eq!(binder("$default$outer$plain$ov$Int$x"), binder("outer"));
}

/// A struct's row, its initializer's struct prefix, and a function's list hold
/// every parameter the check declares: an origin binder in place after the
/// implicit `_mlir_origin` binder its type leaves unbound. A call's solved
/// arguments bind the argument view, without them.
#[test]
fn declares_origin_binders_in_place() {
    let compiled = compile(
        r"
struct View[mut: Bool, //, o: Origin[mut=mut]]:
    var p: Pointer[Int, Self.o]

    def __init__(out self, p: Pointer[Int, Self.o]):
        self.p = p

def read[o: ImmOrigin, n: Int](p: Pointer[Int, o]) -> Int:
    return p[] + n

def main():
    var x = 3
    var v = View(Pointer(to=x))
    print(v.p[], read[n=1](Pointer(to=x)))
",
    );
    let (ctx, _) = compiled.module_at(ModuleStage::Lifetimes).unwrap();
    let declarations = compiled.declarations();
    let names = |params: &DeclaredParams<'_>| {
        (params.params().iter())
            .map(|param| param.pog.name.clone())
            .collect::<Vec<_>>()
    };
    let view = declarations.struct_types(&ctx, "View").unwrap();
    let view = ParamList::held(&ctx, view.expect("`View` is declared").param_list);
    let view = view.params(&ctx);
    assert_eq!(names(&view), ["mut", "$_mlir_origin_o", "o"]);
    assert_eq!(names(&view.argument_view()), Vec::<String>::new());
    let function = |name: &str| {
        let types = declarations.function_types(&ctx, name).unwrap();
        ParamList::held(&ctx, types.expect("the function declares").param_list)
    };
    assert_eq!(
        names(&function("View.__init__").params(&ctx)),
        ["mut", "$_mlir_origin_o", "o"]
    );
    let read = function("read");
    let read = read.params(&ctx);
    assert_eq!(names(&read), ["$_mlir_origin_o", "o", "n"]);
    assert_eq!(names(&read.argument_view()), ["n"]);
}

/// An origin binder whose type names a raw sibling as its `_mlir_origin`, the
/// implicit one of an alias-typed `[o: O]` or a spelled
/// `o: Origin[mut=m, _mlir_origin=r]`, records the link.
#[test]
fn an_origin_binder_records_its_raw_sibling() {
    let compiled = compile(include_str!(
        "../assets/ok/origin_alias_binder_mutability.mojo"
    ));
    let (ctx, _) = compiled.module_at(ModuleStage::Lifetimes).unwrap();
    for callee in ["by_ref", "by_pointer", "spelled"] {
        let types = compiled.declarations().function_types(&ctx, callee);
        let types = types.unwrap().expect("the function declares");
        let list = ParamList::held(&ctx, types.param_list);
        let declared = &list.generator().decls;
        assert!(
            matches!(
                declared.as_slice(),
                [
                    DeclExtra::Value { .. },
                    DeclExtra::Origin { lit: true, .. },
                    DeclExtra::Origin {
                        lit: false,
                        mlir_origin: OptionalBinder::Some(PayloadBinder { slot: 1, .. }),
                        ..
                    },
                ]
            ),
            "{callee} declares {declared:?}"
        );
    }
}

#[test]
fn emits_declarations() {
    emits(STATEMENTS, &["declared"]);
}

#[test]
fn emits_loops_and_branches() {
    emits(STATEMENTS, &["flag"]);
    emits(BRANCHES, &["spin", "pick"]);
}

#[test]
fn emits_compile_time_control_flow() {
    emits(STATEMENTS, &["ct_if", "ct_for"]);
}

#[test]
fn emits_method_frames() {
    emits(
        MEMBERS,
        &[
            "E.__deinit__",
            "E.nothing",
            "E.same",
            "E.flip",
            "E.s",
            "G.m",
        ],
    );
}

#[test]
fn emits_initializer_frames() {
    emits(
        MEMBERS,
        &[
            "E.__init__",
            "G.__init__",
            "R.__init__$ov$",
            "R.__init__$ov$Bool",
            "R.__init__$ov$Bool$Bool",
        ],
    );
}

#[test]
fn emits_trait_default_frames() {
    emits(MEMBERS, &["T.name"]);
}

#[test]
fn emits_binds() {
    emits(BINDS, &["out_bool", "out_early", "binds"]);
}

#[test]
fn emits_moves_and_discards() {
    emits(BINDS, &["moves", "moves_back"]);
}

#[test]
fn emits_reference_parameter_reads_and_writes() {
    emits(BINDS, &["references", "pointer_write"]);
}

#[test]
fn emits_comptime_value_bindings() {
    emits(BINDS, &["comptime_value", "comptime_shadow"]);
    emits(
        include_str!("../assets/ok/comptime_display_binding_reads.mojo"),
        &["values"],
    );
}

#[test]
fn emits_try_regions() {
    emits(TRIES, &["caught", "finally_only", "loops", "parts"]);
}

#[test]
fn emits_raises() {
    emits(TRIES, &["raising", "rethrows", "branches"]);
}

#[test]
fn emits_reraising_handlers() {
    emits(TRIES, &["reraises", "nested"]);
}

#[test]
fn emits_named_results_beside_try() {
    emits(TRIES, &["result_beside"]);
}

#[test]
fn emits_ref_declarations() {
    emits(PLACES, &["r", "sv", "rr", "fr", "ro"]);
}

#[test]
fn emits_stores_into_places() {
    emits(
        PLACES,
        &[
            "I.__init__",
            "Init.__init__",
            "P.set",
            "P.nest",
            "R.__init__",
            "qset",
        ],
    );
}

#[test]
fn emits_reference_results() {
    emits(PLACES, &["get", "getn", "getp", "getb", "P.b_ref"]);
}

#[test]
fn emits_reference_and_field_transfers() {
    emits(PLACES, &["tr", "take"]);
}

#[test]
fn emits_loans_of_reference_copies() {
    emits(PLACES, &["sl"]);
}

#[test]
fn emits_literals_and_parameter_constants() {
    emits(
        LITERALS,
        &["lits", "pc_int", "pc_bool", "pc_dt", "cp", "cpi", "rt"],
    );
}

#[test]
fn emits_literal_materializations() {
    emits(
        MATERIALIZATIONS,
        &["H.__init__", "mat", "out_int", "fl", "i8", "ones"],
    );
}

#[test]
fn emits_builtin_operators() {
    emits(OPERATORS, &["ue", "eqt", "nb"]);
}

#[test]
fn emits_short_circuits() {
    emits(OPERATORS, &["band", "bor"]);
}

#[test]
fn emits_scalar_truthiness() {
    emits(OPERATORS, &["truthy", "not_truthy"]);
}

#[test]
fn emits_conditional_expressions() {
    emits(OPERATORS, &["tern", "tern_s", "tern_ct", "pick"]);
}

#[test]
fn emits_member_reads() {
    emits(
        MEMBER_READS,
        &[
            "copy_int",
            "copy_str",
            "read_bool",
            "chain",
            "through_ref",
            "P.get_b",
            "P.read_mut",
            "addr",
            "Outer.flag",
        ],
    );
}

#[test]
fn emits_callable_constants() {
    emits(CALLABLES, &["fname", "stm", "names", "pst"]);
}

#[test]
fn emits_calls_of_named_values() {
    emits(CALLABLES, &["call_value"]);
    emits(
        include_str!("../assets/ok/initializer_value.mojo"),
        &["run", "P.swapped"],
    );
    emits(CALLED_VALUES, &["raises_through", "statement"]);
    emits(
        include_str!("../assets/ok/nested_callable_parameter_symbol.mojo"),
        &["S.get"],
    );
}

#[test]
fn emits_calls_through_callable_bounds() {
    emits(
        include_str!("../assets/ok/bound_call_storage_receiver_address.mojo"),
        &["twice", "apply"],
    );
    emits(CALLED_VALUES, &["by_ref", "by_mut"]);
}

#[test]
fn emits_invocations() {
    emits(
        CALLED_VALUES,
        &[
            "H.go",
            "H.nested",
            "Outer.go",
            "field_of_ref",
            "lambda_here",
        ],
    );
    emits(
        include_str!("../assets/ok/pack_element_default_construction.mojo"),
        &["Row.defaults"],
    );
}

#[test]
fn emits_reference_results_of_called_values() {
    emits(
        include_str!("../assets/ok/ref_result_through_read_param.mojo"),
        &["main"],
    );
}

#[test]
fn emits_parameter_reads() {
    emits(PARAMETER_READS, &["name", "dt", "dt_sym"]);
}

#[test]
fn emits_direct_calls() {
    emits(
        CALLS,
        &[
            "gi",
            "mk",
            "ints",
            "nested",
            "tr",
            "stmt",
            "ret",
            "bump_twice",
            "Shelf.__init__",
        ],
    );
    emits(STATEMENTS, &["main"]);
}

#[test]
fn emits_raising_calls() {
    emits(RAISES, &["g", "h", "k", "main"]);
}

#[test]
fn emits_copy_constructions() {
    emits(COPIES, &["W.copy", "P.copy", "Box.copy", "make"]);
}

#[test]
fn emits_external_calls() {
    emits(EXTERNAL_CALLS, &["ext"]);
}

#[test]
fn emits_implicit_conversions() {
    emits(
        CONVERSIONS,
        &[
            "Box.wrap",
            "read_only",
            "from_mut",
            "from_read",
            "owned_string",
            "owned_float",
            "owned_none",
            "converted_argument",
            "shown",
            "name_of",
            "name",
            "used_after",
        ],
    );
}

#[test]
fn emits_call_result_loans() {
    emits(
        CALL_LOANS,
        &[
            "type_only",
            "view_of",
            "held",
            "bound",
            "mem_anchor",
            "reg_anchor",
            "stmt_anchor",
            "bind_anchor",
            "cond_anchor",
            "addr_anchor",
            "arm_anchor",
            "and_anchor",
            "store_anchor",
            "elif_anchor",
        ],
    );
    emits(
        include_str!("../assets/ok/construction_lent_mut_converts_to_immutable.mojo"),
        &["Box.read", "Box.mutated"],
    );
}

#[test]
fn emits_call_reference_results() {
    emits(
        CALL_REFERENCES,
        &[
            "outer",
            "fwd",
            "copy_rr",
            "write_rr",
            "store_rr",
            "eval_rr",
            "stmt_rr",
            "ref_rr",
            "nested_rr",
            "field_rr",
            "ref_field",
            "by_value",
            "arg_rr",
            "mut_arg_rr",
            "setup_rr",
            "setup_after",
            "cons_rr",
            "scopy",
            "sstore",
            "swrite",
        ],
    );
    emits(
        include_str!("../assets/ok/ref_return_call_result_field.mojo"),
        &["outer", "read_outer"],
    );
    emits(
        include_str!("../assets/ok/always_inline_nodebug_reference_results.mojo"),
        &["through"],
    );
    emits(
        include_str!("../assets/ok/raw_list_binder_typelist.mojo"),
        &["g2"],
    );
}

#[test]
fn emits_accessor_and_method_references() {
    emits(ACCESSOR_REFERENCES, &["te", "pointee", "lent"]);
    emits(
        include_str!("../assets/ok/guard_statement.mojo"),
        &["tuple_guard"],
    );
    emits(
        include_str!("../assets/ok/delegated_ref_return_projection.mojo"),
        &["KeyIter.__next__"],
    );
    emits(
        include_str!("../assets/ok/origin_of_argument_mut_slot.mojo"),
        &["Cursor.first"],
    );
    emits(
        include_str!("../assets/ok/trait_requirement_own_origin_binder.mojo"),
        &["A.read"],
    );
    emits(
        include_str!("../assets/ok/list_to_span_conversion_borrows.mojo"),
        &["Holder.first"],
    );
    emits(
        include_str!("../assets/ok/array_display_literal_constructor.mojo"),
        &["take", "total"],
    );
    emits(
        include_str!("../assets/ok/pack_element_rebind.mojo"),
        &["Bag.get"],
    );
    emits(
        include_str!("../assets/ok/pack_index_named_method.mojo"),
        &["Bag.at"],
    );
}

#[test]
fn emits_operands_a_reference_reaches() {
    emits(
        REFERENCE_OPERANDS,
        &[
            "local_read",
            "local_retain",
            "result_read",
            "result_retain",
            "borrow_ref",
            "borrow_local",
            "borrow_result",
            "read_ref",
            "read_param",
            "read_result",
            "copy_ref",
            "copy_param",
            "copy_result",
            "copy_result_int",
        ],
    );
    emits(
        include_str!("../assets/ok/origin_of_argument_mut_slot.mojo"),
        &["viewl", "viewref", "Box.cursor_mut", "Box.cursor_ref"],
    );
    emits(
        include_str!("../assets/ok/rebind_assignment.mojo"),
        &["Box.reset", "put_field", "put_through_ref"],
    );
    emits(
        include_str!("../assets/ok/template_method_reference_local.mojo"),
        &["Shelf.size"],
    );
    emits(
        include_str!("../assets/ok/template_method_reference_argument.mojo"),
        &["Counter.__init__", "Shelf.counted", "Shelf.counted_mut"],
    );
    emits(
        include_str!("../assets/ok/template_view_over_loan_carrying_argument.mojo"),
        &["Bag.view"],
    );
}

#[test]
fn emits_temporaries() {
    emits(
        TEMPORARIES,
        &[
            "field",
            "str_field",
            "reg",
            "nested",
            "ife",
            "ifs",
            "ifs2",
            "nested_call",
            "arg_field",
            "m",
            "rl",
            "rp",
            "pcr",
            "rv",
        ],
    );
    emits(
        include_str!("../assets/ok/construction_unread_struct_parameter_instances.mojo"),
        &["mk", "keep"],
    );
    emits(
        include_str!("../assets/ok/fieldwise_constructor_instances.mojo"),
        &["mkf"],
    );
    emits(
        include_str!("../assets/ok/inlined_constructor_unread_struct_parameter.mojo"),
        &["mkg"],
    );
    emits(
        include_str!("../assets/ok/explicit_initializer_call.mojo"),
        &["make", "spread"],
    );
    emits(
        include_str!("../assets/ok/struct_value_member_runtime_read.mojo"),
        &["pick"],
    );
}

#[test]
fn emits_method_calls() {
    emits(
        METHOD_CALLS,
        &[
            "stmt",
            "val",
            "mutr",
            "strlen",
            "chain",
            "member_of_result",
            "field_recv",
            "ref_recv",
            "raising",
            "neg",
            "add",
            "madd",
            "mneg",
            "radd",
            "cmp",
            "chained_ops",
            "result_operand",
            "str_add",
            "is_i8",
            "Box.twice",
            "Box.inner_len",
            "Outer.deep_mut",
        ],
    );
    emits(MEMBERS, &["U.name"]);
    emits(
        include_str!("../assets/ok/guard_statement.mojo"),
        &["struct_guard", "temporary_field_guard"],
    );
    emits(
        include_str!("../assets/ok/template_method_sibling_view.mojo"),
        &["Shelf.view", "Shelf.keys"],
    );
    emits(
        include_str!("../assets/ok/always_inline_nodebug_calls.mojo"),
        &["twice"],
    );
}

#[test]
fn emits_static_method_calls() {
    emits(MEMBERS, &["main"]);
    emits(
        include_str!("../assets/ok/comptime_if_inferred_static_method.mojo"),
        &["S.count", "S.relay"],
    );
    emits(
        include_str!("../assets/ok/contextual_member_static.mojo"),
        &["make"],
    );
    emits(
        include_str!("../assets/ok/int_literal_index_constructor.mojo"),
        &["shifted"],
    );
    emits(
        include_str!("../assets/ok/static_method_reads_struct_value_parameter.mojo"),
        &["W.st", "W.plus"],
    );
}

/// Methods called at explicit compile-time parameters: an instance's and a
/// static one's, one inferring a parameter beside a spelled one, one of a
/// per-call clone, one through a value whose receiver the call does not
/// read, a name, a constant, and a temporary, one with a keyword argument
/// and a default, one that raises, a discarded one, and one on a `mut`
/// receiver that a call returned.
const PARAMETERIZED_CALLS: &str = "\
struct S(Copyable):
    var held: Int

    def __init__(out self, held: Int):
        self.held = held

    def get[n: Int](self) -> Int:
        return n + self.held

    def both[n: Int, T: Writable](self, x: T, y: Int = 2) -> Int:
        print(x)
        return n + y

    def bump[n: Int](mut self) -> Int:
        self.held += n
        return self.held

    def checked[n: Int](self) raises -> Int:
        if n > self.held:
            raise Error(\"small\")
        return n

    def each[*Ts: Writable](self, *args: *Ts) -> Int:
        return Int(args.__len__())

    @staticmethod
    def st[n: Int](x: Int) -> Int:
        return x + n

    @staticmethod
    def plain(x: Int) -> Int:
        return x

@fieldwise_init
struct Tiny(TrivialRegisterPassable):
    var n: Int

    @staticmethod
    def st[k: Int](x: Int) -> Int:
        return x + k

comptime TINY = Tiny(4)

def mk() -> S:
    return S(3)

def instance(s: S) -> Int:
    return s.get[1]() + s.both[2](\"x\", y=3) + s.both[3](4)

def static() -> Int:
    return S.st[1](2)

def unread(s: S) -> Int:
    return s.st[1](2) + s.plain(3) + TINY.st[2](1)

def unread_temporary() -> Int:
    return mk().st[1](2) + mk().plain(3)

def temporary() -> Int:
    return mk().get[1]()

def clone(s: S) -> Int:
    return s.each[Int, String](1, \"a\")

def written(mut s: S):
    _ = s.bump[2]()
    s.bump[3]()

def raising(s: S) raises -> Int:
    return s.checked[1]()

def handled(s: S) -> Int:
    try:
        return s.checked[9]()
    except e:
        return 0

def main() raises:
    var s = S(1)
    written(s)
    print(instance(s), static(), unread(s), unread_temporary(), temporary())
    print(clone(s), raising(s), handled(s))
";

#[test]
fn emits_parameterized_method_calls() {
    emits(
        PARAMETERIZED_CALLS,
        &[
            "instance",
            "static",
            "unread",
            "unread_temporary",
            "temporary",
            "clone",
            "written",
            "raising",
            "handled",
        ],
    );
    emits(
        include_str!("../assets/ok/always_inline_nodebug_struct_calls.mojo"),
        &["generic"],
    );
    emits(
        include_str!("../assets/ok/dtype_float_queries.mojo"),
        &["mantissa_of"],
    );
    emits(
        include_str!("../assets/ok/getattr_param_member.mojo"),
        &["via"],
    );
}

/// References and views a method called at explicit parameters returns: read
/// as a value, bound by a `ref`, borrowed from an argument, written
/// through, passed as an argument, discarded, and a view held in a `var`,
/// received by another method, and passed.
const PARAMETERIZED_REFERENCES: &str = "\
struct Box(Movable):
    var items: List[String]
    var name: String
    var other: String

    def __init__(out self):
        self.items = [String(\"a\")]
        self.name = \"n\"
        self.other = \"o\"

    def view[n: Int](self) -> Span[String, origin_of(self.items)._get_owned_interior[\"element\"]]:
        return Span(self.items)

    def named[n: Int](ref self) -> ref[self.name] String:
        return self.name

    def pick[n: Int, o: Origin](self, ref[o] x: String) -> ref[o] String:
        return x

def takes(s: String, n: Int) -> Int:
    return s.byte_length() + n

def value(b: Box) -> String:
    return b.named[0]()

def bound(mut b: Box):
    ref r = b.named[0]()
    b.other = \"changed\"
    print(r)

def written(mut b: Box):
    b.named[0]() = \"w\"
    b.named[0]() += \"v\"

def argument(b: Box, s: String) -> Int:
    _ = b.named[0]()
    return takes(b.named[0](), 1) + takes(b.pick[1](s), 2)

def chained(b: Box) -> Int:
    return b.named[0]().byte_length()

def viewed() -> Int:
    var b = Box()
    var v = b.view[0]()
    return len(v) + len(b.view[1]())

def main():
    var b = Box()
    bound(b)
    written(b)
    print(value(b), argument(b, \"s\"), chained(b), viewed())
";

#[test]
fn emits_references_parameterized_methods_return() {
    emits(
        PARAMETERIZED_REFERENCES,
        &["value", "bound", "written", "argument", "chained", "viewed"],
    );
    emits(
        include_str!("../assets/ok/match_guard_optional.mojo"),
        &["double"],
    );
    emits(
        include_str!("../assets/ok/typelist_element_through_bound.mojo"),
        &["first_of"],
    );
    emits(
        include_str!("../assets/ok/parameterized_method_receiver_lifetimes.mojo"),
        &[
            "pick",
            "viewed",
            "referred",
            "reached_through_a_value",
            "reached_after_a_move",
            "reached_through_a_temporary",
        ],
    );
}

/// Consuming receivers: a `deinit` one transferred out of a name or a
/// field, memory-only or register-passable, copied, or a temporary; a
/// `var` one over a call's result, a name, or a field the check copies;
/// and a `^` lending its place to a reading method.
const CONSUMING_CALLS: &str = "\
struct S(Movable):
    def __init__(out self):
        pass

    def done(deinit self):
        pass

def finish(var s: S):
    s^.done()

struct R(RegisterPassable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def done(deinit self) -> Int:
        return self.v

struct H(Movable):
    var r: R

    def __init__(out self):
        self.r = R(1)

    def close(deinit self) -> Int:
        return self.r^.done()

def take(var r: R) -> Int:
    return r^.done()

struct M(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def consume(var self) -> Int:
        return self.v

def mk() -> M:
    return M(1)

def owned_call() -> Int:
    return mk().consume()

def owned_name(var m: M) -> Int:
    return m^.consume()

@fieldwise_init
struct C(ImplicitlyCopyable):
    var value: Int

    def spend(var self) -> Int:
        return self.value

@fieldwise_init
struct Purse(Copyable):
    var held: C

    def total(self, coin: C) -> Int:
        return coin.spend() + self.held.spend()

def main():
    finish(S())
    _ = take(R(2))
    _ = H().close()
    _ = owned_call()
    _ = owned_name(M(2))
    _ = Purse(C(1)).total(C(2))
";

#[test]
fn emits_consuming_method_calls() {
    emits(
        CONSUMING_CALLS,
        &[
            "finish",
            "take",
            "H.close",
            "owned_call",
            "owned_name",
            "Purse.total",
        ],
    );
    emits(
        include_str!("../assets/ok/always_inline_nodebug_destructor.mojo"),
        &["Holder.renew"],
    );
    emits(
        include_str!("../assets/ok/template_method_copied_consuming_receiver.mojo"),
        &["Shelf.pick", "Shelf.count", "Shelf.capped"],
    );
    emits(
        include_str!("../assets/ok/trait_default_wrapper_conventions.mojo"),
        &["S.take"],
    );
    emits(
        include_str!("../assets/ok/template_method_explicit_destroy_call.mojo"),
        &["Desk.lease"],
    );
    emits(include_str!("../assets/ok/lane_keyed_hash.mojo"), &["fnv"]);
}

/// Calls through a trait bound and membership tests: a requirement
/// called on a bound receiver, and `in` and `not in` over a struct
/// declaring `__contains__` and over a `List`.
const BOUND_CALLS: &str = "\
trait Tr:
    def m(self) -> Int:
        ...

struct S(Tr, Copyable):
    def __init__(out self):
        pass

    def m(self) -> Int:
        return 1

def through[T: Tr](t: T) -> Int:
    return t.m()

@fieldwise_init
struct Bag(Copyable):
    var n: Int

    def __contains__(self, x: Int) -> Bool:
        return x == self.n

def has(b: Bag, x: Int) -> Bool:
    return x in b

def lacks(b: Bag, x: Int) -> Bool:
    return x not in b

def in_list(l: List[Int], x: Int) -> Bool:
    return x in l

def main():
    _ = through(S())
    _ = has(Bag(1), 1)
    _ = lacks(Bag(1), 1)
    _ = in_list([1, 2], 2)
";

#[test]
fn emits_calls_through_bounds() {
    emits(BOUND_CALLS, &["through"]);
    emits(
        include_str!("../assets/ok/destructure_sequence_targets.mojo"),
        &["pair_sum"],
    );
    emits(
        include_str!("../assets/ok/bound_operator_requirement_call.mojo"),
        &["add2", "same", "bigger"],
    );
    emits(
        include_str!("../assets/ok/copyable_iterator_reference_aggregate.mojo"),
        &["take"],
    );
    emits(
        include_str!("../assets/ok/template_method_copied_consuming_receiver.mojo"),
        &["Purse.total"],
    );
}

#[test]
fn emits_initializer_witnesses() {
    emits(
        include_str!("../assets/ok/always_inline_nodebug_type_construction.mojo"),
        &["make", "dup", "Box.__init__"],
    );
    emits(
        include_str!("../assets/ok/type_param_copy_construction.mojo"),
        &["dup"],
    );
}

#[test]
fn emits_literal_index_conversions() {
    emits(
        include_str!("../assets/ok/int_literal_index_constructor.mojo"),
        &["Len.__init__$ov$IntLiteral"],
    );
}

#[test]
fn emits_membership_tests() {
    emits(BOUND_CALLS, &["has", "lacks", "in_list"]);
}

#[test]
fn emits_materialized_and_rebound_receivers() {
    emits(
        include_str!("../assets/ok/comptime_alias_ref_receiver.mojo"),
        &["f", "h"],
    );
    emits(
        include_str!("../assets/ok/static_string_parameter.mojo"),
        &["width"],
    );
    emits(
        include_str!("../assets/ok/static_string_parameter_equality.mojo"),
        &["same"],
    );
    emits(
        include_str!("../assets/ok/conditional_type_converts_to_arm.mojo"),
        &[
            "take",
            "use_result",
            "Dispatch.call",
            "Dispatch.call_after_assert",
        ],
    );
    emits(
        include_str!("../assets/ok/template_method_variadic_struct.mojo"),
        &["Bag.twice"],
    );
    emits(
        "struct M(Copyable, Movable):\n    var v: Int\n\
         \x20   def __init__(out self, v: Int):\n        self.v = v\n\
         \x20   def __init__(out self, *, copy: Self):\n        self.v = copy.v\n\
         \x20   def __init__(out self, *, deinit move: Self):\n        self.v = move.v\n\
         \x20   def __deinit__(deinit self):\n        print(\"del\", self.v)\n\
         \x20   def show(self):\n        print(\"show\", self.v)\n\
         \x20   def eat(var self):\n        print(\"eat\", self.v)\n\n\
         def shows(r: M):\n    (M(22) if r.v < 0 else M(23)).show()\n\n\
         def eats(r: M):\n    (M(20) if r.v > 0 else M(21)).eat()\n\n\
         def main():\n    shows(M(1))\n    eats(M(1))\n",
        &["shows", "eats"],
    );
}

const SUBSCRIPT_READS: &str = "\
struct S(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __getitem__(self, i: Int) -> Int:
        return self.v

struct R(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __getitem__(self, i: Int) raises -> Int:
        if i > 3:
            raise Error(\"big\")
        return self.v + i

    def __getitem__(self, i: Int, j: Int) -> Int:
        return self.v + i * j

struct Grid(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __getitem_param__[i: Int](self) -> Int:
        return self.v + i

struct K(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __getitem_param__[T: AnyType](self) -> Int:
        return self.v

def subscript(s: S) -> Int:
    return s[1]

def get(r: R) raises -> Int:
    return r[1]

def guarded(r: R) -> Int:
    try:
        return r[9]
    except e:
        return -1

def two(r: R) -> Int:
    return r[2, 3]

def lit_temp() -> Int:
    return Grid(5)[1]

def lit_local(g: Grid) -> Int:
    return g[2]

def keyed(k: K) -> Int:
    return k[Int]

def main() raises:
    var r = R(10)
    print(subscript(S(1)), get(r), guarded(r), two(r))
    print(lit_temp(), lit_local(Grid(3)), keyed(K(4)))
";

#[test]
fn emits_subscript_reads() {
    emits(
        SUBSCRIPT_READS,
        &[
            "subscript",
            "get",
            "guarded",
            "two",
            "lit_temp",
            "lit_local",
            "keyed",
        ],
    );
    emits(
        include_str!("../assets/ok/match_sequence_fixed_length.mojo"),
        &["pair_sum"],
    );
    emits(
        include_str!("../assets/ok/forwarded_parameter_instances.mojo"),
        &[
            "subscript_fwd",
            "subscript_div_fwd",
            "subscript_expr_fwd",
            "subscript_reader",
        ],
    );
}

const RAISING_SUBSCRIPT_OPERANDS: &str = "\
struct S(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __getitem__(self, i: Int) raises -> Int:
        if i > 5:
            raise Error(\"big\")
        return self.v + i

def two(s: S) raises -> Int:
    return s[1] + s[2]

def main() raises:
    print(two(S(3)))
";

#[test]
fn emits_variadic_frames() {
    emits(
        include_str!("../assets/ok/always_inline_nodebug_collectors.mojo"),
        &["cnt", "second", "owned", "emit", "inner"],
    );
    emits(
        include_str!("../assets/ok/kwargs_keyed_read.mojo"),
        &["pick", "forward"],
    );
    emits(RAISING_SUBSCRIPT_OPERANDS, &["two"]);
}

const TRUTHINESS_CALLS: &str = "\
struct H(Movable):
    var n: Int
    var s: String

    def __init__(out self, n: Int):
        self.n = n
        self.s = String(\"h\")

    def __bool__(self) -> Bool:
        return self.n > 0

struct M(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __bool__(mut self) -> Bool:
        self.n -= 1
        return self.n > 0

def make(n: Int) -> H:
    return H(n)

def temp() -> Int:
    if make(2):
        return 1
    return 0

def neg(h: H) -> Bool:
    return not h

def loop_count(var m: M) -> Int:
    var c = 0
    while m:
        c = c + 1
    return c

def str_test(s: String) -> Bool:
    if s:
        return True
    return False

def ternary(h: H) -> Int:
    return 1 if h else 2

def main():
    print(temp(), neg(H(0)), loop_count(M(3)), str_test(String(\"a\")), ternary(H(1)))
";

const CHAINED_COMPARISONS: &str = "\
struct S(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __lt__(self, other: Self) -> Bool:
        return self.v < other.v

struct R(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __lt__(self, other: Int) -> Bool:
        return self.v < other

    def __le__(self, other: Int) -> Bool:
        return self.v <= other

    def __gt__(self, other: Int) -> Bool:
        return self.v > other

struct Big(Movable):
    var name: String
    var v: Int

    def __init__(out self, name: String, v: Int):
        self.name = name
        self.v = v

    def __gt__(self, other: Int) -> Bool:
        return self.v > other

    def __lt__(self, other: Int) -> Bool:
        return self.v < other

struct Ticker(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __gt__(mut self, other: Int) -> Bool:
        self.v = self.v + 1
        return self.v > other

    def __lt__(self, other: Int) -> Bool:
        return self.v < other

struct Counter(ImplicitlyCopyable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __gt__(self, other: Int) -> Bool:
        return self.n > other

struct Bumper(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __gt__(self, mut other: Counter) -> Bool:
        other.n = other.n + 1
        return self.v > other.n

struct B:
    def __init__(out self):
        pass

    def __getitem__(self, i: Int) -> S:
        return S(i)

struct H(ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __lt__[T: Intable](self, o: T) -> Bool:
        return self.v < Int(o)

@fieldwise_init
struct P(Equatable, ImplicitlyCopyable):
    var v: Int

    def __eq__(self, other: Self) -> Bool:
        return self.v == other.v

def side(n: Int) -> Int:
    return n

def make(name: String, v: Int) -> Big:
    return Big(name, v)

def int_chain(a: Int, b: Int) -> Bool:
    return a < b < 3

def string_chain(a: String, b: String, c: String) -> Bool:
    return a < b <= c

def string_locals() -> Bool:
    var a = String(\"a\")
    var b = String(\"b\")
    var c = String(\"c\")
    return a < b <= c

def reflected_r() -> Bool:
    var r = R(5)
    return 0 < r < 100

def reflected_r_le() -> Bool:
    var r = R(5)
    return 0 < r <= 5

def reflected_temporaries() -> Bool:
    return side(1) < make(\"t\", 4) < side(9)

def reflected_float() -> Bool:
    var x: Float64 = 1.5
    return 0 < x < 100

def reflected_mut_receiver() -> Bool:
    var t = Ticker(3)
    return 0 < t < 10

def reflected_mut_middle() -> Bool:
    var n = 3
    var t = Ticker(3)
    return n < 2 < t

def reflected_mut_argument() -> Bool:
    var c = Counter(1)
    var bumper = Bumper(5)
    var lo = 0
    return lo < 1 < c < bumper

def list_elements(xs: List[S]) -> Bool:
    return xs[0] < xs[1] < xs[2]

def list_elements_long(xs: List[S]) -> Bool:
    return xs[0] < xs[1] < xs[2] < xs[3]

def by_value_subscript() -> Bool:
    var b = B()
    return S(0) < b[2] < S(5)

def bools() -> Bool:
    var t = True
    var f = False
    return f < t <= f

def simd_scalars() -> Bool:
    var x = Int32(2)
    return Int32(1) < x <= Int32(1)

def literal_argument() -> Bool:
    var h = H(1)
    return h < 2 < 3

def literals() -> Bool:
    return 1 < 2 < 3

def temporaries_ne() -> Bool:
    return P(1) != P(1) != P(2)

def places_eq() -> Bool:
    var j = P(9)
    var k = P(9)
    var l = P(9)
    return j == k == l

def operator_middle(m: Int, k: Int) -> Bool:
    return m > k + 50 < 1000

def computed_middles(m: Int, x: Float64) -> Bool:
    return m < side(4) < side(5) < 9 and 0 < x * 2.0 < 100

@fieldwise_init
struct Bumped(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, *, copy: Self):
        print(\"copy\", copy.v)
        self.v = copy.v

    def __lt__(self, mut o: Self) -> Bool:
        print(\"lt\", self.v, o.v)
        o.v += 10
        return self.v < o.v

@fieldwise_init
struct Holder:
    var s: Bumped

@fieldwise_init
struct Counted(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, *, copy: Self):
        print(\"copy\", copy.v)
        self.v = copy.v

    def __lt__(mut self, o: Self) -> Bool:
        print(\"lt\", self.v, o.v)
        self.v += 1
        return self.v < o.v

    def __le__(self, o: Self) -> Bool:
        print(\"le\", self.v, o.v)
        return self.v <= o.v

@fieldwise_init
struct Viewed(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, *, copy: Self):
        print(\"copy\", copy.v)
        self.v = copy.v

    def __lt__(ref self, ref o: Self) -> Bool:
        print(\"lt\", self.v, o.v)
        return self.v < o.v

    def __le__(ref self, ref o: Self) -> Bool:
        print(\"le\", self.v, o.v)
        return self.v <= o.v

struct M(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __lt__(self, o: Self) -> Bool:
        return self.v < o.v

@fieldwise_init
struct C(Copyable, Movable):
    var t: Int

def bump(mut w: C) -> Int:
    w.t += 100
    return 0

def lent_field_middle() -> Bool:
    var k = Bumped(1)
    var holder = Holder(Bumped(2))
    var l = Bumped(30)
    return k < holder.s < l

def lent_middles() -> Bool:
    var a = Bumped(1)
    var b = Bumped(2)
    var c = Bumped(3)
    var d = Bumped(40)
    return a < b < c < d

def lent_receivers() -> Bool:
    var w = Counted(0)
    var x = Counted(2)
    var y = Counted(3)
    var z = Counted(40)
    return w < x <= y < z

def ref_operands() -> Bool:
    var p = Viewed(1)
    var q = Viewed(2)
    var r = Viewed(3)
    return p < q <= r

def transferred_middle() -> Bool:
    var n1 = M(1)
    var n2 = M(2)
    var n3 = M(3)
    var n4 = M(4)
    return n1 < n2^ < n3 < n4

def field_operand() -> Bool:
    var l = C(4)
    return l.t > bump(l) + 50 < 1000

def main():
    pass
";

const VALUE_AND_OR: &str = "\
@fieldwise_init
struct Flag(Boolable, ImplicitlyCopyable, Writable):
    var v: Int

    def __bool__(self) -> Bool:
        return self.v != 0

    def write_to(self, mut writer: Some[Writer]):
        writer.write(\"Flag(\", self.v, \")\")

struct W(Copyable, Movable, Writable):
    var raw: Int

    def __init__(out self, *, raw: Int):
        self.raw = raw

    @implicit
    def __init__(out self, v: Int):
        self.raw = v * 10

    def __bool__(self) -> Bool:
        return self.raw > 30

    def write_to(self, mut writer: Some[Writer]):
        writer.write(\"W\", self.raw)

struct Tracked(Boolable, Copyable, Writable):
    var v: Int
    var name: String

    def __init__(out self, v: Int, name: String):
        self.v = v
        self.name = name

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        self.name = copy.name + \"'\"

    def __bool__(self) -> Bool:
        return self.v != 0

    def write_to(self, mut writer: Some[Writer]):
        writer.write(self.name)

def make(v: Int, name: String) -> Tracked:
    return Tracked(v, name)

def pick[T: Boolable & ImplicitlyCopyable & Writable](a: T, b: T) -> T:
    return a or b

def int_or(n: Int) -> Int:
    return n or 2

def lit_or(n: Int) -> Int:
    return 2 or n

def float_or(f: Float64) -> Float64:
    return f or 3

def int_and(n: Int) -> Int:
    return n and 5

def conv_construct(n: Int) -> W:
    return n or W(50)

def simd_or(v: SIMD[DType.int32, 4]) -> SIMD[DType.int32, 4]:
    return Int32(0) or v

def str_or(s: String) -> String:
    return \"\" or s

def lits() -> String:
    return \"\" or \"a\"

def tracked_or() -> Tracked:
    return make(0, \"a\") or make(1, \"b\")

def tracked_and() -> Tracked:
    return make(0, \"e\") and make(4, \"f\")

def tracked_move(var x: Tracked) -> Tracked:
    return make(0, \"h\") or x^

def flag_or(a: Flag, b: Flag) -> Flag:
    return a or b

def same(a: String) -> Int:
    var s = StringSlice(a) or StringSlice(a)
    return s.byte_length()

def main():
    print(pick(Flag(0), Flag(3)), int_or(0), lit_or(0), float_or(0.0), int_and(4))
    print(conv_construct(2), conv_construct(0), simd_or(SIMD[DType.int32, 4](1, 0, 3, 4)))
    print(str_or(String(\"s\")), lits(), tracked_or(), tracked_and())
    print(tracked_move(Tracked(1, \"x\")), flag_or(Flag(0), Flag(2)), same(String(\"q\")))
";

const OMITTED_DEFAULTS: &str = "\
def blend(a: Int, b: Int = 10, c: Int = 100) -> Int:
    return a + b + c


def scale(x: Float64, factor: Float64 = 0.5) -> Float64:
    return x * factor


def first(a: Int, b: Int = 2, /) -> Int:
    return a + b


def label(s: String = \"x\") -> Int:
    return s.byte_length()


def omitted() -> Int:
    var total = blend(1)
    total = total + blend(2, 3)
    if scale(4.0) == 2.0:
        total = total + first(1)
    return total


def keywords() -> Int:
    return blend(c=3, a=1)


def by_address() -> Int:
    return label()


struct Counter:
    @staticmethod
    def start(base: Int = 7) -> Int:
        return base


def static_default() -> Int:
    return Counter.start()


def main():
    print(omitted())
    print(keywords())
    print(by_address())
    print(static_default())
";

const KEYWORD_CALLS: &str = "\
def kw(a: Int, b: Int) -> Int:
    return a * 10 + b

def mixed(a: Int, b: Int, c: Int) -> Int:
    return a * 100 + b * 10 + c

def ko(a: Int, *, k: Int) -> Int:
    return a - k

def text(a: Int, s: String) -> Int:
    return a + s.byte_length()

def reordered() -> Int:
    return kw(b=1, a=2)

def mixed_order() -> Int:
    return mixed(1, c=3, b=2)

def keyword_only() -> Int:
    return ko(1, k=2)

def places() -> Int:
    var x = 4
    var y = 5
    return kw(b=x, a=y)

def by_address() -> Int:
    var s = String(\"abc\")
    return text(s=s, a=1)

def pointer_to() -> Int:
    var x = 7
    var p = Pointer(to=x)
    return p[]

struct C(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v + 1

    def dup(self) -> Self:
        return Self(copy=self)

struct G[n: Int](Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v + Self.n

def generic_copy[n: Int](c: G[n]) -> Int:
    return G[n](copy=c).v

struct M:
    @staticmethod
    def make(a: Int, b: Int) -> Int:
        return a - b

    def __init__(out self):
        pass

    def own2(self, x: Int, y: Int) -> Int:
        return x * 10 + y

def static_keywords() -> Int:
    return M.make(b=1, a=3)

def method_keywords() -> Int:
    var m = M()
    var x = 1
    var y = 2
    return m.own2(y=y, x=x)

def view_read(l: List[Int]) -> Span[Int, origin_of(l)._get_owned_interior[\"element\"]]:
    return l[0 : len(l)]

def byte_slice(s: String) -> Int:
    return s[byte=0:1].byte_length()

struct Grid:
    def __init__(out self):
        pass

    def __getitem__(self, i: Int, *, at: Int) -> Int:
        return i * 10 + at

def keyword_subscript() -> Int:
    var g = Grid()
    return g[1, at=2]

trait Diff:
    def h(self, a: Int, b: Int) -> Int:
        ...

struct D(Diff):
    def __init__(out self):
        pass

    def h(self, a: Int, b: Int) -> Int:
        return a - b

def bound_keywords[X: Diff](x: X) -> Int:
    return x.h(b=1, a=3)

def main():
    print(reordered(), mixed_order(), keyword_only(), places(), by_address(), pointer_to())
    print(C(1).dup().v, generic_copy(G[3](4)), static_keywords(), method_keywords())
    var l: List[Int] = [1, 2]
    print(view_read(l)[1], byte_slice(String(\"xy\")), keyword_subscript(), bound_keywords(D()))
";

#[test]
fn emits_omitted_defaults() {
    emits(
        OMITTED_DEFAULTS,
        &["omitted", "keywords", "by_address", "static_default"],
    );
    emits(
        include_str!("../assets/ok/error_heap_message_drop.mojo"),
        &["f", "g"],
    );
    emits(
        include_str!("../assets/ok/converting_default_reads_erased_struct_parameter.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/default_argument_owned_linear.mojo"),
        &["make"],
    );
    emits(
        include_str!("../assets/ok/template_method_defaulted_argument.mojo"),
        &["Named.position", "Named.reaped", "Named.tag_twice"],
    );
    emits(
        include_str!("../assets/ok/template_method_bound_defaulted_argument.mojo"),
        &["Holder.one_default", "Holder.keywords_swapped"],
    );
    emits(
        include_str!("../assets/ok/bound_requirement_default_at_call.mojo"),
        &["subscript", "called"],
    );
}

#[test]
fn emits_keyword_calls() {
    emits(
        KEYWORD_CALLS,
        &[
            "reordered",
            "mixed_order",
            "keyword_only",
            "places",
            "by_address",
            "pointer_to",
            "C.dup",
            "generic_copy",
            "static_keywords",
            "method_keywords",
            "view_read",
            "byte_slice",
            "keyword_subscript",
            "bound_keywords",
        ],
    );
}

#[test]
fn emits_chained_comparisons() {
    emits(
        CHAINED_COMPARISONS,
        &[
            "int_chain",
            "string_chain",
            "string_locals",
            "reflected_r",
            "reflected_r_le",
            "reflected_temporaries",
            "reflected_float",
            "reflected_mut_receiver",
            "reflected_mut_middle",
            "reflected_mut_argument",
            "list_elements",
            "list_elements_long",
            "by_value_subscript",
            "bools",
            "simd_scalars",
            "literal_argument",
            "literals",
            "temporaries_ne",
            "places_eq",
            "operator_middle",
            "computed_middles",
            "lent_field_middle",
            "lent_middles",
            "lent_receivers",
            "ref_operands",
            "transferred_middle",
            "field_operand",
        ],
    );
    for (fixture, bodies) in [
        (
            include_str!("../assets/ok/chained_comparison.mojo"),
            &["in_range"][..],
        ),
        (
            include_str!("../assets/ok/chained_comparison_mut_operand.mojo"),
            &["generic_chain"],
        ),
        (
            include_str!("../assets/ok/chained_comparison_converted_middle.mojo"),
            &["in_mask"],
        ),
        (
            include_str!("../assets/ok/chained_comparison_link_drop_order.mojo"),
            &["ordered"],
        ),
        (
            include_str!("../assets/ok/reflected_comparisons.mojo"),
            &["above_chain"],
        ),
        (
            include_str!("../assets/ok/bound_operator_requirement_call.mojo"),
            &["ascending"],
        ),
        (
            include_str!("../assets/ok/where_refined_bound_requirement_order.mojo"),
            &["ascending"],
        ),
    ] {
        emits(fixture, bodies);
    }
}

#[test]
fn emits_truthiness_and_value_and_or() {
    emits(
        TRUTHINESS_CALLS,
        &["temp", "neg", "loop_count", "str_test", "ternary"],
    );
    emits(
        include_str!("../assets/ok/boolable_bound_not.mojo"),
        &["negate"],
    );
    emits(
        include_str!("../assets/ok/condition_truthiness_reads_in_place.mojo"),
        &["H.check", "gen"],
    );
    emits(
        include_str!("../assets/ok/truthiness_raising_bool.mojo"),
        &["test"],
    );
    emits(
        include_str!("../assets/ok/truthiness_operand_by_address.mojo"),
        &["H.check", "gbool"],
    );
    emits(
        VALUE_AND_OR,
        &[
            "pick",
            "int_or",
            "lit_or",
            "float_or",
            "int_and",
            "conv_construct",
            "simd_or",
            "str_or",
            "lits",
            "tracked_or",
            "tracked_and",
            "tracked_move",
            "flag_or",
            "same",
        ],
    );
    emits(
        include_str!("../assets/ok/and_or_value_operands.mojo"),
        &["pick"],
    );
}

/// A memory-only `and`/`or` or conditional expression used in the result
/// slot its arms move into.
#[test]
fn emits_conditional_results_by_address() {
    emits(
        include_str!("../assets/ok/and_or_result_by_address.mojo"),
        &[
            "byte_length",
            "both",
            "receivers",
            "arguments",
            "tests",
            "transferred",
            "borrowed",
            "views",
            "registers",
        ],
    );
    emits(
        include_str!("../assets/ok/and_or_value_operands.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/truthiness_operand_by_address.mojo"),
        &["main"],
    );
}

#[test]
fn emits_read_packs() {
    emits(
        "@fieldwise_init\nstruct P(Copyable, Writable):\n    var x: Int\n    var s: String\n\n\
         def mk() -> String:\n    return \"m\"\n\n\
         def local_int():\n    var x = 1\n    print(x)\n\n\
         def local_str():\n    var s = String(\"a\")\n    print(s)\n\n\
         def field(p: P):\n    print(p.x, p.s)\n\n\
         def elem(l: List[Int]):\n    print(l[0])\n\n\
         def refb():\n    var s = String(\"a\")\n    ref r = s\n    print(r)\n\n\
         def value():\n    print(mk())\n\n\
         def param_int(n: Int, t: String):\n    print(n, t, 1)\n\n\
         def inplace(x: String) -> String:\n    var s = String(x, 1)\n    return s\n\n\
         def risky[*Ts: Writable](*args: *Ts) raises:\n    pass\n\n\
         def raising(s: String) raises:\n    risky(s, 1)\n\n\
         def main() raises:\n    print(1)\n    local_int()\n    _ = inplace(\"a\")\n",
        &[
            "local_int",
            "local_str",
            "field",
            "elem",
            "refb",
            "value",
            "param_int",
            "inplace",
            "raising",
            "main",
        ],
    );
    emits(
        include_str!("../assets/ok/static_reference_result_argument.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/construction_lent_mut_converts_to_immutable.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/conditional_expression_transfer.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/one_field_register_struct_value.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/nested_copy_lifecycle.mojo"),
        &["main"],
    );
}

/// Elements of a `read` pack with no place of their own: built-in
/// operators' results over scalars, vectors' lanes, and optionals, beside
/// places; and fields of a value walrus's result, a name's addressed in
/// its slot and a call's bound to one.
const PACK_VALUES: &str = r#"
@fieldwise_init
struct R(TrivialRegisterPassable, Writable):
    var x: Int
    var b: Bool

@fieldwise_init
struct N(TrivialRegisterPassable, Writable):
    var r: R
    var y: Int

@fieldwise_init
struct P(Copyable, Writable):
    var x: Int
    var s: String

def negated(a: Int, b: Int, t: Bool):
    print(not (a == b), not t, a < b)

def bools(t: Bool, f: Bool):
    print(~t, t & f, t | f, t ^ f, t == f)

def optional(o: Optional[Int]):
    print(not (o is None), o is None)

def beside(s: String, n: Int):
    print(s, not (n == 1), s, n < 2)

def lanes(v: SIMD[DType.int32, 4]):
    print(v[0], v[1] < v[2], not (v[0] == v[1]))

def walrus_field(p: P):
    var t = P(9, "t")
    print((t := p.copy()).x, t.s)

def walrus_name(r: R):
    var t = R(9, True)
    print((t := r).x, (t := r).b)

def walrus_nested(n: N):
    var t = N(R(9, True), 9)
    print((t := n).r.x, not (t := n).r.b)

def main():
    negated(1, 2, True)
    bools(True, False)
    optional(3)
    beside("s", 1)
    lanes(SIMD[DType.int32, 4](1, 2, 3, 4))
    walrus_field(P(1, "p"))
    walrus_name(R(2, False))
    walrus_nested(N(R(1, False), 2))
"#;

/// Truthiness tests of vectors, whose `__bool__` takes the name's value:
/// a parameter, a local, a `ref` binding, a field, and a `comptime` value.
const VECTOR_TRUTH: &str = r"
@fieldwise_init
struct V(Copyable):
    var v: SIMD[DType.int32, 4]

def parameter(v: SIMD[DType.int32, 4]) -> Bool:
    if v:
        return not v
    return False

def local() -> Int:
    var v = SIMD[DType.int32, 4](1, 2, 3, 4)
    return 1 if v else 2

def bound(mut v: SIMD[DType.int32, 4]) -> Bool:
    ref r = v
    if r:
        return not r
    return not v

def field(v: V) -> Bool:
    if v.v:
        return not v.v
    return False

def constant():
    comptime C = SIMD[DType.int32, 2](1, 0)
    if C:
        print(not C)

def main():
    var v = SIMD[DType.int32, 4](2)
    print(parameter(v), local(), bound(v), field(V(v)))
    constant()
";

#[test]
fn emits_pack_elements_with_no_place() {
    emits(
        PACK_VALUES,
        &[
            "negated",
            "bools",
            "optional",
            "beside",
            "lanes",
            "walrus_field",
            "walrus_name",
            "walrus_nested",
            "main",
        ],
    );
    for source in [
        include_str!("../assets/ok/optional_is_none.mojo"),
        include_str!("../assets/ok/bool_declared_operators.mojo"),
        include_str!("../assets/ok/truthiness_raising_bool.mojo"),
        include_str!("../assets/ok/kgen_string_call_parameter.mojo"),
        include_str!("../assets/ok/llvm_intrinsic.mojo"),
        include_str!("../assets/ok/mlir_pop_select.mojo"),
        include_str!("../assets/ok/c_string_span_views.mojo"),
        include_str!("../assets/ok/external_call_write_stdout.mojo"),
    ] {
        emits(source, &["main"]);
    }
}

#[test]
fn emits_truthiness_of_vectors() {
    emits(
        VECTOR_TRUTH,
        &["parameter", "local", "bound", "field", "constant", "main"],
    );
    emits(
        include_str!("../assets/ok/simd_conversion_members.mojo"),
        &["main"],
    );
}

#[test]
fn emits_method_read_packs() {
    emits(
        "@fieldwise_init\nstruct P(Writable):\n    var v: Int\n\n\
         \x20   def write_to(self, mut w: Some[Writer]):\n        w.write(\"p\", self.v)\n\n\
         struct L(Copyable):\n    var n: Int\n\n\
         \x20   def __init__(out self):\n        self.n = 0\n\n\
         \x20   def log[*Ts: Writable](self, tag: Int, *args: *Ts):\n        pass\n\n\
         def logs(l: L, s: String):\n    l.log(1, s, 2)\n\n\
         def bound[W: Writer](mut w: W, s: String):\n    w.write(s, 1)\n\n\
         def main():\n    print(P(1))\n    logs(L(), \"a\")\n    var t = String()\n    bound(t, \"b\")\n",
        &["P.write_to$ov$Some$u5B$Writer$u5D$$Writer", "logs", "bound"],
    );
    emits(
        include_str!("../assets/ok/typed_raise_converts_to_context_error.mojo"),
        &["raise_int"],
    );
}

/// Owned `*args` packs: transfers, copies, literals, temporaries, and a
/// `Bool` reference passed to one, a default filled beside one, a raising
/// callee, a method's, and the pack a tuple display constructs with.
const OWNED_PACKS: &str = "\
def take[*Ts: Movable](var *args: *Ts):
    pass

def tagged[*Ts: Movable](tag: Int, var *args: *Ts, last: Int = 2):
    pass

def risky[*Ts: Movable](var *args: *Ts) raises:
    pass

def mk() -> String:
    return \"m\"

struct L(Copyable):
    var s: String

    def __init__(out self):
        self.s = \"l\"

    def take[*Ts: Movable](self, var *args: *Ts):
        pass

def moved(var s: String):
    take(s^, 1)

def copied(s: String, n: Int, l: L):
    take(s.copy(), n, l.s.copy(), mk())

def empty():
    take()

def filled(var s: String):
    tagged(1, s^)

def raising(var s: String) raises:
    risky(s^, 1)

def method(l: L, var s: String):
    l.take(s^, mk())

def element(t: Tuple[Bool, Int]):
    take(t[0], t[1])

def display(var s: String) -> Tuple[String, Int]:
    return (s^, 1)

def unpacked():
    var a, b = (True, False)
    _ = a
    _ = b

def main() raises:
    moved(\"a\")
    copied(\"b\", 1, L())
    empty()
    filled(\"c\")
    raising(\"d\")
    method(L(), \"e\")
    element((True, 1))
    _ = display(\"f\")
    unpacked()
";

#[test]
fn emits_owned_packs() {
    emits(
        OWNED_PACKS,
        &[
            "moved", "copied", "empty", "filled", "raising", "method", "element", "display",
            "unpacked", "main",
        ],
    );
    emits(
        include_str!("../assets/ok/access_beside_live_ref_binding.mojo"),
        &["tuple_elements"],
    );
    emits(
        include_str!("../assets/ok/trait_requirement_variadic_collector.mojo"),
        &["feed"],
    );
}

/// Homogeneous `*xs: T` lists: places, literals, temporaries, transfers,
/// reference results, and `ref` bindings passed to one, a default filled
/// beside one, an empty one, a raising callee, and a method's.
const VARIADIC_LISTS: &str = "\
struct L(Copyable):
    var s: String
    var n: Int

    def __init__(out self):
        self.s = \"l\"
        self.n = 3

    def total(self, *xs: Int) -> Int:
        return len(xs) + self.n

    def owned(self, var *xs: String) -> Int:
        return len(xs)

    def name(self) -> ref[self.s] String:
        return self.s


def total(*xs: Int) -> Int:
    return len(xs)


def joined(*xs: String) -> Int:
    return len(xs)


def taken(var *xs: String) -> Int:
    return len(xs)


def tagged(tag: String, *xs: Int, scale: Int = 2) -> Int:
    return len(xs) * scale


def generic[T: Copyable](*xs: T) -> Int:
    return len(xs)


def risky(*xs: String) raises -> Int:
    return len(xs)


def mk() -> String:
    return \"m\"


def ints(a: Int) -> Int:
    var b = 4
    return total(a, 2, b, a + b)


def empty() -> Int:
    return total() + joined()


def strings(s: String, l: L) -> Int:
    var t = String(\"t\")
    return joined(s, t, l.s, \"lit\", mk(), l.name())


def fields(l: L) -> Int:
    return total(l.n, l.n)


def moved(var s: String, t: String) -> Int:
    return taken(s^, t.copy(), \"lit\", mk())


def filled() -> Int:
    return tagged(\"a\", 1, 2) + tagged(\"b\", 1, scale=4)


def generics(s: String, n: Int) -> Int:
    return generic(s, s) + generic(n, 2)


def raising(s: String) raises -> Int:
    return risky(s, \"x\")


def method(l: L, var s: String) -> Int:
    return l.total(1, l.n) + l.owned(s^, mk())


def refs(mut l: L) -> Int:
    ref r = l.s
    ref n = l.n
    return joined(r, l.s) + total(n, l.n)


def bound(l: L):
    var s = joined(l.s)
    _ = s


def elems(v: List[String], n: List[Int]) -> Int:
    return joined(v[0], v[1]) + total(n[0], n[1])


def mutable(mut a: Int, mut s: String) -> Int:
    return total(a, a) + joined(s, s)


def main() raises:
    var l = L()
    print(ints(1), empty(), strings(\"s\", l), fields(l), moved(\"a\", \"b\"))
    print(filled(), generics(\"a\", 2), raising(\"r\"), method(l, \"z\"))
    print(refs(l))
    bound(l)
    print(elems([\"a\", \"b\"], [1, 2]))
    var a = 1
    var s = String(\"q\")
    print(mutable(a, s))
";

#[test]
fn emits_variadic_lists() {
    emits(
        VARIADIC_LISTS,
        &[
            "ints", "empty", "strings", "fields", "moved", "filled", "generics", "raising",
            "method", "refs", "bound", "elems", "mutable",
        ],
    );
    emits(
        include_str!("../assets/ok/trait_requirement_variadic_collector.mojo"),
        &["total", "scaled", "main"],
    );
    emits(
        include_str!("../assets/ok/variadic_list_temporary_destroyed.mojo"),
        &["main"],
    );
}

/// Variadic accessors: reads, stores, a raising setter's, compound stores
/// through values and references, a pack's, one reached through a bound,
/// and destructured leaves.
const VARIADIC_SUBSCRIPTS: &str = "\
struct Grid(Copyable):
    var last: Int

    def __init__(out self):
        self.last = 0

    def __getitem__(self, *idx: Int) -> Int:
        var s = 0
        for i in idx:
            s += i
        return s + self.last

    def __setitem__(mut self, *idx: Int, value: Int):
        var s = 0
        for i in idx:
            s += i
        self.last = s * value


struct Named:
    var s: String

    def __init__(out self):
        self.s = \"n\"

    def __getitem__(self, *idx: String) raises -> String:
        var s = self.s.copy()
        for i in idx:
            s += i
        return s

    def __setitem__(mut self, *idx: String, value: String) raises:
        self.s = value.copy()


struct Refd:
    var a: Int

    def __init__(out self):
        self.a = 1

    def __getitem__(ref self, *idx: Int) -> ref[self.a] Int:
        return self.a


struct Packed:
    def __init__(out self):
        pass

    def __getitem__[*Ts: Writable](self, *idx: *Ts) -> Int:
        return 7


trait Indexed:
    def __getitem__(self, *idx: Int) -> Int:
        ...


struct Impl(Indexed):
    def __init__(out self):
        pass

    def __getitem__(self, *idx: Int) -> Int:
        return len(idx)


def reads(g: Grid, a: Int) -> Int:
    var b = 2
    return g[a, b, 3] + g[5] + g[a + b, g.last]


def stores(mut g: Grid, a: Int):
    g[1, a] = 10
    g[a] = a
    g[a, a, a] = g[1, 2]


def augmented(mut g: Grid, a: Int):
    g[1, a] += 3


def named(mut n: Named, k: String) raises -> String:
    n[k, \"b\"] = \"v\"
    n[k] = \"w\"
    return n[k, \"c\"]


def refd(mut r: Refd, i: Int) -> Int:
    r[i, 1] = 9
    r[i] += 4
    return r[i, 0]


def packed(p: Packed, s: String) -> Int:
    return p[1, s] + p[\"a\"]


def bounded[T: Indexed](t: T) -> Int:
    return t[1, 2] + t[3]


def pair(mut g: Grid):
    g[1, 2], g[3] = (4, 5)


def temps(mut g: Grid, a: Int):
    g[a + 1, 2] += 3
    g[4, 5] += a


def bump(mut x: Int):
    x += 1


def back(mut g: Grid, a: Int):
    bump(g[a, 1])


def main() raises:
    var g = Grid()
    print(reads(g, 1))
    stores(g, 2)
    print(g.last)
    augmented(g, 2)
    print(g.last)
    temps(g, 2)
    back(g, 2)
    print(g.last)
    var n = Named()
    print(named(n, \"k\"))
    var r = Refd()
    print(refd(r, 1))
    print(packed(Packed(), \"s\"), bounded(Impl()))
    pair(g)
    print(g.last)
";

#[test]
fn emits_variadic_subscripts() {
    emits(
        VARIADIC_SUBSCRIPTS,
        &[
            "reads",
            "stores",
            "augmented",
            "named",
            "refd",
            "packed",
            "bounded",
            "pair",
            "temps",
            "back",
            "main",
        ],
    );
    emits(
        include_str!("../assets/ok/variadic_subscript_collector.mojo"),
        &["main"],
    );
}

/// A tuple holding a `Pointer`, consumed by the method called on it, keeps
/// the loans it carries, and an argument converted from a reference result
/// reads it at the call's setup.
#[test]
fn emits_consumed_and_converted_operands_beside_tuples() {
    emits(
        include_str!("../assets/ok/tuple_reverse_concat_pointer_elements.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/reference_argument_read_at_call_setup.mojo"),
        &["main"],
    );
}

/// Displays bound to parameters beside operands evaluated where written:
/// positional, by reordered keywords, nested, a dictionary's of tuples, of
/// `in`, and of a setter and a method, whose assigned value is built where
/// written.
const DISPLAY_ORDER: &str = r"
def both(a: List[Int], b: Tuple[Int, Int], c: List[Int]) -> Int:
    return a[0] + b[0] + c[0]


def nest(a: List[List[Int]], b: Tuple[Int, Int], c: Dict[Int, Tuple[Int, Int]]) -> Int:
    return len(a) + b[0] + len(c)


def bump(mut x: Int) -> Int:
    x += 1
    return x


def s1() -> Int:
    var x = 1
    return both([x, 2], (bump(x), 4), [x, bump(x)])


def s2() -> Int:
    var x = 1
    return both(c=[x, 2], b=(bump(x), 4), a=[x, bump(x)])


def s3() -> Int:
    var x = 1
    return nest([[x], [2, 3]], (x, 1), {x: (bump(x), 3), 4: (x, 6)})


def s4() -> Int:
    var x = 1
    var d: Dict[Int, Tuple[Int, Int]] = {x: (bump(x), 3), 4: (x, 6)}
    return len(d)


def s5() -> Bool:
    var x = 1
    var l: List[List[Int]] = [[x, 2], [3]]
    return [x, 2] in l and [3] == l[1]


def s6():
    var l: List[List[Int]] = [[1, 2], [3]]
    l[0] = [4, 5]
    l.append([7])
    l = [[8]]
    l += [[9]]


def main():
    print(s1(), s2(), s3(), s4(), s5())
    s6()
";

/// Empty displays, an initializer list's keyword and `copy=` entries, one
/// at a type parameter, a raising callee with a default, and a receiver's
/// display.
const DISPLAY_SHAPES: &str = r#"
from std.collections import Set


@fieldwise_init
struct P(ImplicitlyCopyable, Movable):
    var a: Int
    var b: Int


def take(p: P, xs: List[Int], *, tag: Int = 3) raises -> Int:
    if tag == 9:
        raise Error("nine")
    return p.a + xs[0] + tag


def empty() -> Int:
    var d: Dict[Int, Int] = {}
    var s: Set[Int] = {}
    var l: List[Int] = []
    return len(d) + len(s) + len(l)


def copied(p: P) -> P:
    return {copy=p}


def make[T: Defaultable & Movable]() -> T:
    return {}


def raising(x: Int) raises -> Int:
    return take({x, 2}, [x, 4]) + take(tag=9, xs=[x], p={1, x})


def lens(n: Int) -> Int:
    return len([n, 2, 3]) + len({n, 1})


def main():
    print(empty(), copied({4, 5}).a, make[Int](), lens(7))
    try:
        print(raising(1))
    except e:
        print(e)
"#;

/// Reads of a compile-time tuple the check materialized, each an accessor
/// call over a value built where the read is written.
const MATERIALIZED_READS: &str = r"
def one[n: Int]() -> Int:
    comptime t: Tuple[Int, Int] = {n, n * 2}
    return t[0]


def two[n: Int]() -> Int:
    comptime t: Tuple[Int, Int] = {n, n * 2}
    return t[0] + t[1]


def tup[n: Int]() -> Int:
    comptime t = (n, n * 2)
    return t[0] + t[1]


def take(a: Int, b: Int) -> Int:
    return a + b


def args[n: Int]() -> Int:
    comptime t = (n, n * 2)
    return take(t[0], t[1])


def main():
    print(one[1](), two[2](), tup[3](), args[4]())
";

/// Defaults and collectors a call's fill builds at an operator's, a
/// comparison chain's, or a display's setup, and in the parts of a `try`.
const FILLED_OPERANDS: &str = r#"
@fieldwise_init
struct Box(Copyable, Movable):
    var v: Int


def pick(ref l: Box, i: Int = 0) -> ref[l.v] Int:
    return l.v


def add(x: Int, by: Int = 7) -> Int:
    return x + by


def many(*xs: Int) -> Int:
    return xs[0]


def take(a: List[Int], b: Int, c: List[Int]) -> Int:
    return a[0] + b + c[0]


def chain(mut l: Box) -> Bool:
    return pick(l) < add(l.v) < many(add(3), 20) + 100


def arith(mut l: Box) -> Int:
    return pick(l) + add(1) * many(4, add(2))


def mixed(mut l: Box) -> Int:
    return take([add(1), 2], pick(l) + add(2), [many(5, 6)]) + take(c=[add(9)], a=[pick(l)], b=add(3))


def member(l: List[List[Int]]) -> Bool:
    return [add(1), 2] in l


def tried(mut l: Box) raises -> Int:
    var r = 0
    try:
        r = take([add(1)], pick(l), [2])
        if r > 100:
            raise Error("big")
    except e:
        r = take([1], 2, [add(3)])
    else:
        r += take([add(2)], many(1, add(2)), [3])
    finally:
        r += take([4], add(5), [many(6)])
    return r


def main() raises:
    var l = Box(1)
    print(chain(l), arith(l), mixed(l), member([[8, 2]]), tried(l))
"#;

/// Elements read out of a call's reference result.
const REFERENCE_ELEMENTS: &str = r#"
@fieldwise_init
struct Box(Copyable, Movable):
    var v: Int


def pick(ref l: Box, i: Int = 0) -> ref[l.v] Int:
    return l.v


def one(a: List[Int]) -> Int:
    return a[0]


def add(x: Int, by: Int = 7) -> Int:
    return x + by


def two(a: Int, b: Int) -> Int:
    return a + b


def elem(mut l: Box) -> Int:
    return one([pick(l)])


def plus(mut l: Box) -> Int:
    return one([pick(l) + add(2)])


def arg(mut l: Box) -> Int:
    return two(pick(l) + add(2), 1)


def tup(mut l: Box) -> Int:
    return (pick(l), 2)[0]


def bound(mut l: Box) -> Int:
    var xs: List[Int] = [pick(l), 2]
    return xs[0]


def main():
    var b = Box(1)
    print(elem(b), plus(b), arg(b), tup(b), bound(b))


@fieldwise_init
struct S(Copyable, Movable):
    var s: String


def name(ref l: S, i: Int = 0) -> ref[l.s] String:
    return l.s


def names(l: S) -> Int:
    var xs: List[String] = [name(l), "b"]
    var t = (name(l), 3)
    return xs[0].byte_length() + t[1]
"#;

/// Reads of literal variables beside an operand evaluated where written.
const LITERAL_READS: &str = r"
def add(a: Int, b: Int) -> Int:
    return a + b


def reads() -> Int:
    var a: IntLiteral[(7).value] = 7
    var b: IntLiteral[(2).value] = 2
    return add(a, Int(b) + 1) + add(a, b)


def main():
    print(reads())
";

#[test]
fn emits_display_constructions() {
    emits(
        "def main():\n    var xs: List[Int] = [1, 2, 3]\n    print(len(xs))\n",
        &["main"],
    );
    emits(
        include_str!("../assets/ok/initializer_list_keyword_entries.mojo"),
        &[
            "make",
            "pair",
            "twice",
            "Pair.swapped",
            "Holder.view",
            "main",
        ],
    );
    emits(
        include_str!("../assets/ok/match_sequence_fixed_length.mojo"),
        &["main"],
    );
    emits(DISPLAY_ORDER, &["s1", "s2", "s3", "s4", "s5", "s6", "main"]);
    emits(
        DISPLAY_SHAPES,
        &["empty", "copied", "make", "raising", "lens", "main"],
    );
    emits(MATERIALIZED_READS, &["one", "two", "tup", "args"]);
    emits(
        REFERENCE_ELEMENTS,
        &["elem", "plus", "arg", "tup", "bound", "names"],
    );
}

/// The values and slots a call's fill makes are numbered in the order the
/// finished body lays its calls out, whatever setup builds them.
#[test]
fn emits_filled_operands_at_every_setup() {
    emits(
        FILLED_OPERANDS,
        &["chain", "arith", "mixed", "member", "tried", "main"],
    );
}

/// A literal variable materialized at its parameter's type is read at the
/// call's setup.
#[test]
fn emits_literal_reads_at_the_setup() {
    emits(LITERAL_READS, &["reads"]);
    for source in [
        include_str!("../assets/ok/int_literal_construction_copy.mojo"),
        include_str!("../assets/ok/int_literal_pow_dunder.mojo"),
        include_str!("../assets/ok/int_literal_value_type.mojo"),
        include_str!("../assets/ok/literal_operator_dunders.mojo"),
    ] {
        emits(source, &["main"]);
    }
}

const CONVERTING_RAISES: &str = "\
@fieldwise_init
struct MyErr(Writable):
    var code: Int

    def write_to(self, mut w: Some[Writer]):
        w.write(\"e\", self.code)


def bad() raises MyErr:
    raise MyErr(1)


def conv() raises:
    bad()


struct Box:
    var n: Int

    def __init__(out self):
        self.n = 1

    def __getitem__(self, i: Int) raises MyErr -> Int:
        if i > 0:
            raise MyErr(2)
        return self.n

    def __contains__(self, i: Int) raises MyErr -> Bool:
        if i > 0:
            raise MyErr(3)
        return True

    def __bool__(self) raises MyErr -> Bool:
        if self.n > 1:
            raise MyErr(4)
        return True

    def get(self, i: Int) raises MyErr -> Int:
        if i > 0:
            raise MyErr(5)
        return i

    def __add__(self, i: Int) raises MyErr -> Int:
        if i > 0:
            raise MyErr(6)
        return i


def sub(b: Box) raises -> Int:
    return b[1]


def has(b: Box) raises -> Bool:
    return 1 in b


def truth(b: Box) raises -> Int:
    if b:
        return 1
    return 0


def meth(b: Box) raises -> Int:
    return b.get(1)


def oper(b: Box) raises -> Int:
    return b + 1


def owned_err() raises String:
    raise String(\"s\")


def conv_owned() raises:
    owned_err()


def in_try():
    try:
        bad()
    except e:
        pass


def main():
    var b = Box()
    try:
        conv()
    except e:
        print(e)
    try:
        _ = sub(b)
    except e:
        print(e)
    try:
        _ = has(b)
    except e:
        print(e)
    try:
        _ = truth(b)
    except e:
        print(e)
    try:
        _ = meth(b)
    except e:
        print(e)
    try:
        _ = oper(b)
    except e:
        print(e)
    try:
        conv_owned()
    except e:
        print(e)
    in_try()
";

#[test]
fn emits_converting_raises() {
    emits(
        CONVERTING_RAISES,
        &["conv", "sub", "has", "truth", "meth", "oper", "conv_owned"],
    );
    emits(
        include_str!("../assets/ok/typed_raise_converts_to_context_error.mojo"),
        &["call_code", "call_typed", "second"],
    );
    emits(
        include_str!("../assets/ok/try_typed_except_clauses.mojo"),
        &["converts_to_error", "typed_then_rest", "nested_finally"],
    );
}

const FOR_LOOPS: &str = "\
def rng():
    for i in range(3):
        pass

def refs(l: List[Int]):
    for ref x in l:
        var y = x

def refref(mut l: List[Int]):
    for ref x in l:
        ref y = x
        y = 5

def refread(l: List[Int]) -> Int:
    var t = 0
    for ref x in l:
        ref y = x
        t = y
    return t

def vals(l: List[Int]) -> Int:
    var t = 0
    for x in l:
        t = x
    return t

def copies(l: List[Int]) -> Int:
    var t = 0
    for var x in l:
        t = x
    return t

def owned(var l: List[String]):
    for s in l^:
        _ = s

def temp() -> Int:
    var n = 0
    for c in String(\"ab\").codepoints():
        n = 1
    return n

def elses(l: List[Int]) -> Int:
    for x in l:
        if x == 2:
            break
    else:
        return 1
    return 0

def early(l: List[Int]) -> Int:
    for x in l:
        return x
    return 0

def gen[C: Iterable](c: C) -> Int:
    var n = 0
    for x in c:
        n = n + 1
    return n

def total[*values: Int]() -> Int:
    var s = 0
    for v in values:
        s = s + v
    return s

def main():
    rng()
    var l: List[Int] = [1, 2]
    refs(l)
    refref(l)
    _ = refread(l)
    _ = vals(l)
    _ = copies(l)
    owned([\"a\"])
    _ = temp()
    _ = elses(l)
    _ = early(l)
    _ = gen(l)
    _ = total[1, 2]()
";

#[test]
fn emits_for_loops() {
    emits(
        FOR_LOOPS,
        &[
            "rng", "refs", "refref", "refread", "vals", "copies", "owned", "temp", "elses",
            "early", "gen", "total",
        ],
    );
}

/// Probe programs: augmented assignments through an in-place dunder over
/// a local, a parameter, and a field; and subscript stores, plain and
/// augmented, through a getter's reference or a value getter and a setter,
/// with one index or two.
const STORES: &str = "\
struct Box(Copyable):
    var items: List[Int]

    def __init__(out self):
        self.items = [1, 2]

    def __getitem__(self, i: Int) -> Int:
        return self.items[i]

    def __setitem__(mut self, i: Int, v: Int):
        self.items[i] = v


struct Grid(Copyable):
    var items: List[Int]

    def __init__(out self):
        self.items = [1, 2, 3, 4]

    def __getitem__(self, i: Int, j: Int) -> Int:
        return self.items[i * 2 + j]

    def __setitem__(mut self, i: Int, j: Int, v: Int):
        self.items[i * 2 + j] = v


struct Pt(Copyable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x


def aug():
    var a = True
    a ^= True


def aug_int(mut n: Int, mut p: Pt):
    n += 2
    p.x *= 3


def lst(mut l: List[Int]):
    l[0] = 1


def lst_aug(mut l: List[Int]):
    l[0] += 1


def strs(mut l: List[String]):
    l[0] = \"x\"


def boxed(mut b: Box):
    b[0] = 5


def boxed2(mut b: Box) -> Int:
    b[0] = 5
    b[1] = 6
    var k = 3
    return k


def boxed_aug(mut b: Box):
    b[1] += 5


def grid(mut g: Grid):
    g[0, 1] = 7
    g[1, 0] += 2


def main():
    aug()
    var n = 1
    var p = Pt(2)
    aug_int(n, p)
    var l: List[Int] = [1, 2]
    lst(l)
    lst_aug(l)
    var s: List[String] = [\"a\"]
    strs(s)
    var b = Box()
    boxed(b)
    _ = boxed2(b)
    boxed_aug(b)
    var g = Grid()
    grid(g)
    print(n, p.x, l[0], s[0], b[0], b[1], g[0, 1], g[1, 0])
";

#[test]
fn emits_augmented_assignments() {
    emits(STORES, &["aug", "aug_int", "lst_aug", "boxed_aug"]);
    emits(
        include_str!("../assets/ok/guard_statement.mojo"),
        &["var_guard"],
    );
    emits(
        include_str!("../assets/ok/inplace_subscript_ref.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/inplace_subscript_multi.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/inplace_subscript_once.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/inplace_subscript_raises_try.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/keyword_subscript_ref_store.mojo"),
        &["main"],
    );
    emits(include_str!("../assets/ok/unsafe_pointer.mojo"), &["main"]);
    emits(
        include_str!("../assets/ok/augmented_store_copies_nothing.mojo"),
        &["accumulate"],
    );
}

#[test]
fn emits_subscript_stores() {
    emits(STORES, &["lst", "strs", "boxed", "boxed2", "grid"]);
    emits(
        "def st(mut l: List[Bool]):\n    l[0] = True\n\n\
         def main():\n    var l = List[Bool]()\n    l.append(False)\n    st(l)\n",
        &["st"],
    );
    emits(
        "struct Conv(Movable):\n    var s: Int\n\n    def __init__(out self):\n        self.s = 0\n\n\
         \x20   def __getitem__(self, i: Int) -> Int:\n        return self.s\n\n\
         \x20   def __setitem__(mut self, i: Int, v: Int) raises:\n        self.s = v\n\n\
         def raising(mut c: Conv, i: Int, v: Int) raises:\n    c[i] = v\n\n\
         def main() raises:\n    var c = Conv()\n    raising(c, 1, 2)\n",
        &["raising"],
    );
    emits(include_str!("../assets/ok/dunder_setitem.mojo"), &["main"]);
    emits(
        include_str!("../assets/ok/subscript_store_setter_by_element_type.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/pointer_augmented_literal_offset.mojo"),
        &["main"],
    );
}

/// Written-back subscripts over a value getter and its setter: a field
/// store's base, a nested setter's receiver, a `mut` argument, and a
/// method's receiver, one after another.
const WRITE_BACKS: &str = "\
struct P(ImplicitlyCopyable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __getitem__(self, i: Int) -> Int:
        return self.x

    def __setitem__(mut self, i: Int, v: Int):
        self.x = v

    def bump(mut self):
        self.x += 1


struct S(Movable):
    var p: P

    def __init__(out self):
        self.p = P(1)

    def __getitem__(self, i: Int) -> P:
        return self.p

    def __setitem__(mut self, i: Int, v: P):
        self.p = v


def bump(mut p: P, n: Int):
    p.x += n


def field(mut s: S, i: Int):
    s[i].x = 9


def nested(mut s: S, i: Int):
    s[i][1] = 7


def argument(mut s: S, i: Int):
    bump(s[i], i + 1)


def receiver(mut s: S):
    s[0].bump()
    s[0].x = 9


def main():
    var s = S()
    field(s, 0)
    nested(s, 0)
    argument(s, 0)
    receiver(s)
";

#[test]
fn emits_write_backs() {
    emits(WRITE_BACKS, &["field", "nested", "argument", "receiver"]);
    emits(
        include_str!("../assets/ok/subscript_write_back_raises.mojo"),
        &[
            "receiver",
            "argument",
            "field",
            "converted",
            "typed",
            "negated",
        ],
    );
    for fixture in [
        include_str!("../assets/ok/subscript_write_back.mojo"),
        include_str!("../assets/ok/subscript_write_back_lifecycle.mojo"),
        include_str!("../assets/ok/sliced_subscript_write_back.mojo"),
    ] {
        emits(fixture, &["main"]);
    }
}

/// A value getter's result read, not written back, is a temporary.
#[test]
fn emits_value_getter_temporaries() {
    for fixture in [
        include_str!("../assets/ok/inplace_subscript_value.mojo"),
        include_str!("../assets/ok/by_value_subscript_temporary_drop.mojo"),
    ] {
        emits(fixture, &["main"]);
    }
}

/// Destructuring assignments over a tuple parameter or a call's result,
/// none over a display, whose `VariadicPack` is not emitted: declared,
/// assigned, and `ref` leaves, nested ones borrowed and taken, a field, a
/// getter's reference, and a setter as leaves, with one index or two,
/// raising or not, and a `for` target's.
const DESTRUCTURING: &str = "\
struct Pair(Copyable):
    var x: Int
    var s: String

    def __init__(out self):
        self.x = 0
        self.s = \"\"


struct Row(Movable):
    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, i: Int) -> Int:
        return self.n

    def __setitem__(mut self, i: Int, v: Int):
        self.n = v


struct Grid(Movable):
    var s: String

    def __init__(out self):
        self.s = \"\"

    def __getitem__(self, i: Int, j: Int) -> String:
        return self.s

    def __setitem__(mut self, i: Int, j: Int, v: String) raises:
        self.s = v


def mixed() -> Tuple[Int, String]:
    return (1, \"x\")


def deep() -> Tuple[Int, Tuple[String, Tuple[Int, Int]]]:
    return (1, (String(\"n\"), (3, 4)))


def assigned(t: Tuple[Bool, Bool]):
    var a: Bool
    var b: Bool
    a, b = t


def declared(t: Tuple[Int, String]) -> Int:
    var a, b = t
    _ = b
    return a


def taken() -> Int:
    var a, b = mixed()
    _ = b
    return a


def discarded() -> Int:
    var a, _ = mixed()
    return a


def nested(t: Tuple[Int, Tuple[Int, Int]]) -> Int:
    var a, (b, c) = t
    return a + b + c


def nested_taken() -> Int:
    var a, (b, (c, _)) = deep()
    _ = b
    return a + c


def nested_ref() -> Int:
    (var a, (ref b, var c)) = deep()
    print(b)
    return a + c[0]


def refs(t: Tuple[Int, Tuple[String, Int]]) -> Int:
    (ref a, (ref b, _)) = t
    print(b)
    return a


def fields(mut p: Pair, t: Tuple[Int, String]):
    p.x, p.s = t


def elements(mut l: List[String], t: Tuple[String, String]):
    l[1], l[0] = t


def tuple_elements(mut t: Tuple[Int, Int], u: Tuple[Int, Int]):
    t[1], t[0] = u


def rows(mut r: Row, t: Tuple[Int, Int]) -> Int:
    var n = 0
    r[0], n = t
    return n


def grids(mut g: Grid, t: Tuple[String, String]) raises:
    g[0, 1], g[1, 0] = t


def loops(l: List[Tuple[Int, String]]):
    for a, b in l:
        print(a, b)
    for var a, b in l:
        print(a, b)


def main() raises:
    assigned((True, False))
    _ = declared((1, \"a\"))
    _ = taken()
    _ = discarded()
    _ = nested((1, (2, 3)))
    _ = nested_taken()
    _ = nested_ref()
    _ = refs((1, (\"r\", 2)))
    var p = Pair()
    fields(p, (1, \"f\"))
    var l: List[String] = [\"a\", \"b\"]
    elements(l, (\"c\", \"d\"))
    var t = (1, 2)
    tuple_elements(t, (3, 4))
    var r = Row()
    _ = rows(r, (5, 6))
    var g = Grid()
    grids(g, (\"g\", \"h\"))
    loops([(1, \"i\")])
    print(p.x, l[0], t[0], r[0], g[0, 0])
";

#[test]
fn emits_destructuring() {
    emits(
        DESTRUCTURING,
        &[
            "assigned",
            "declared",
            "taken",
            "discarded",
            "nested",
            "nested_taken",
            "nested_ref",
            "refs",
            "fields",
            "elements",
            "tuple_elements",
            "rows",
            "grids",
            "loops",
        ],
    );
    emits(
        include_str!("../assets/ok/destructure_through_references.mojo"),
        &[
            "through_getter",
            "through_field",
            "through_pointer",
            "bind_elements",
            "into_parameters",
            "into_reference",
            "into_setter",
        ],
    );
    emits(
        include_str!("../assets/ok/destructure_shadows_parameter.mojo"),
        &["in_branch", "in_loop", "nested"],
    );
}

/// Comprehensions: a list, a set, and a dictionary one, filtered, over two
/// clauses, and nested; a bare, `ref`, `var`, and transferred target, and a
/// destructuring one; a source borrowed, owned, and temporary; and the
/// collection returned, bound, passed, received, indexed, iterated, and
/// discarded.
const COMPREHENSIONS: &str = "\
struct Pair(Copyable):
    var x: Int
    var s: String

    def __init__(out self, x: Int):
        self.x = x
        self.s = \"p\"


def plain(l: List[Int]) -> List[Int]:
    return [x for x in l]


def filtered(l: List[Int]) -> List[Int]:
    return [x for x in l if x > 1]


def dictionary(l: List[Int]) -> Dict[Int, Int]:
    return {k: k * k for k in l}


def distinct(l: List[String]) -> Int:
    var s = {x for x in l if x}
    return len(s)


def product(l: List[Int], m: List[Int]) -> List[Int]:
    return [x + y for x in l if x > 1 for y in m if y != x]


def nested(l: List[Int]) -> List[List[Int]]:
    return [[x + y for y in l] for x in l]


def ranged(n: Int) -> List[String]:
    return [String(i) for i in range(n)]


def refs(l: List[String]) -> List[String]:
    return [x + \"!\" for ref x in l]


def variables(l: List[String]) -> List[String]:
    return [x for var x in l]


def moved(var l: List[String]) -> List[String]:
    return [x^ for x in l^]


def fields(l: List[Pair]) -> List[String]:
    return [p.s for p in l if p.x > 0]


def entries(l: List[Tuple[Int, String]]) -> Dict[Int, String]:
    return {a: b for a, b in l}


def leaves(l: List[Tuple[Int, Tuple[Int, Int]]]) -> List[Int]:
    return [a + b + c for a, (b, c) in l]


def argument(l: List[Int]) -> Int:
    return len([x for x in l])


def receiver(l: List[Int]) -> Int:
    return [x + 1 for x in l].copy()[1]


def element(l: List[Int]) -> Int:
    return [x + 1 for x in l][0]


def looped(l: List[Int]) -> Int:
    var n = 0
    for x in [v + 1 for v in l]:
        n += x
    return n


def tried(l: List[Int]) -> Int:
    try:
        var v = [x for x in l]
        return len(v)
    except:
        return 0


def boxed(l: List[Int]) -> List[Int]:
    var r: List[Int]
    r = [x for x in l]
    return r^


def discarded(l: List[Int]):
    _ = [x for x in l]


def arms(c: Bool, l: List[Int]) -> List[Int]:
    return [x for x in l] if c else [x + 1 for x in l]


def shadowed(x: List[Int]) -> List[Int]:
    return [x for x in x]


def inwhile(l: List[Int]) -> Int:
    var n = 0
    while n < 5:
        n += len([x for x in l]) + 1
    return n


def named(l: List[Int], out r: List[Int]):
    r = [x for x in l]


def closures(l: List[Int]) -> List[Int]:
    def add(x: Int) -> Int:
        return x + 1

    return [add(x) for x in l]


def views(l: List[String]) -> List[Int]:
    return [len(s.codepoints()) for s in l]


def main() raises:
    var l: List[Int] = [1, 2, 3]
    print(plain(l), filtered(l), dictionary(l)[2])
    print(distinct([\"a\", \"\", \"a\"]), product(l, l), nested(l), ranged(3))
    print(refs([\"a\"]), variables([\"b\"]), moved([\"c\"]), fields([Pair(1)]))
    print(entries([(1, \"e\")])[1], leaves([(1, (2, 3))]))
    print(argument(l), receiver(l), element(l), looped(l), tried(l), boxed(l))
    discarded(l)
    print(arms(True, l), arms(False, l), shadowed(l), inwhile(l), named(l))
    print(closures(l), views([\"ab\"]))
";

/// Truthiness tests of a value no reference or a reference reaches: a loop
/// target, a parameter, and a `ref` binding of a place or of a getter's
/// result.
const TESTED_REFERENCES: &str = "\
def loops(l: List[String]) -> Int:
    var n = 0
    for x in l:
        if x:
            n += 1
    for ref x in l:
        if not x:
            n += 1
    return n


def parameters(s: String, mut t: String, ref u: String) -> Int:
    if s:
        return 1
    if t:
        return 2
    if u:
        return 3
    return 0


def bindings(l: List[String], o: Optional[Int]) -> Int:
    ref r = l[0]
    if r:
        return 1
    var s = String(\"a\")
    ref t = s
    if t:
        return 2
    ref p = o
    if p:
        return 3
    return 0


def main():
    var t = String(\"t\")
    var u = String(\"u\")
    var l: List[String] = [\"a\"]
    print(loops(l), parameters(\"s\", t, u), bindings(l, 1))
";

#[test]
fn emits_comprehensions() {
    emits(
        COMPREHENSIONS,
        &[
            "plain",
            "filtered",
            "dictionary",
            "distinct",
            "product",
            "nested",
            "ranged",
            "refs",
            "variables",
            "moved",
            "fields",
            "entries",
            "leaves",
            "argument",
            "receiver",
            "element",
            "looped",
            "tried",
            "boxed",
            "discarded",
            "arms",
            "shadowed",
            "inwhile",
            "named",
            "closures",
            "views",
        ],
    );
    emits(
        include_str!("../assets/ok/template_method_comprehension.mojo"),
        &["Bag.paired", "Bag.grid", "Bag.drained"],
    );
    emits(
        include_str!("../assets/ok/raising_iter_call_edge.mojo"),
        &["comprehension"],
    );
    emits(
        include_str!("../assets/ok/comprehension_temporary_source_drop.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/variadic_collector_forwarded_and_borrowed.mojo"),
        &["comprehension"],
    );
}

#[test]
fn emits_tests_of_references() {
    emits(TESTED_REFERENCES, &["loops", "parameters", "bindings"]);
}

/// A `match` case's declaration is not run, its name another slot's:
/// an earlier case's read of the same path or a cluster's discriminant, read
/// as a value, written through, captured, moved out of a copy, and tested
/// under a `|`.
const MATCH_ALIASES: &str = r#"
# A later case's payload names the first case's read.
def payload(o: Optional[Int]) -> Int:
    match o:
        case .some(0):
            return 0
        case .some(x) if x > 10:
            return x - 10
        case .some(var y):
            y += 1
            return y
        case .none:
            return -1

# The aliased slot is a `ref` binding, written through.
def bump(mut o: Optional[String]):
    match o:
        case .some("a"):
            print("a")
        case .some(ref s):
            s += "!"
        case .none:
            pass

def elements(xs: List[Int]) -> Int:
    match xs:
        case [1 as a, _]:
            return a
        case [(2 | 3) as b, c]:
            return b * c
        case [_ as d, *_]:
            return d
        case _:
            return 0

def nested(o: Optional[Optional[Int]]) -> Int:
    match o:
        case .some(.some(1)):
            return 1
        case .some(.some(x)):
            return x * 2
        case .some(.none):
            return -1
        case _:
            return -2

def captured(o: Optional[Int]) -> Int:
    match o:
        case .some(0):
            return 0
        case .some(x):
            def add(n: Int) {var x} -> Int:
                return n + x

            return add(1)
        case .none:
            return -1

def either(o: Optional[Int]) -> Int:
    match o:
        case .some(1 | 2):
            return 12
        case .some((3 | 4) as x):
            return x
        case .some(x):
            return -x
        case .none:
            return 0

def pairs(p: Tuple[String, Int]) -> String:
    match p:
        case ("a", n):
            return String(n)
        case (s, 1):
            return s.copy()
        case (var s, n):
            return s^

def views(xs: List[String]) -> Int:
    match xs:
        case ["a", *_]:
            return 1
        case [ref s, "b"]:
            return s.byte_length()
        case [s, t]:
            return s.byte_length() + t.byte_length()
        case _:
            return 0

def main():
    print(payload(Optional(4)))
    var o = Optional(String("b"))
    bump(o)
    print(elements([1, 2]))
    print(nested(Optional(Optional(1))))
    print(captured(Optional(5)))
    print(either(Optional(2)))
    print(pairs(("a", 3)))
    print(views(["a"]))
"#;

#[test]
fn emits_names_a_match_aliases() {
    emits(
        MATCH_ALIASES,
        &[
            "payload", "bump", "elements", "nested", "captured", "either", "pairs", "views", "main",
        ],
    );
    emits(
        include_str!("../assets/ok/match_sequence_as_register_element.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/match_enum_cases_optional.mojo"),
        &["describe", "refine", "main"],
    );
}

/// Expression statements: a bare name or field is a place nothing reads,
/// and a literal, an operator, a comparison chain, and a display evaluate.
#[test]
fn emits_discarded_expressions() {
    emits(
        include_str!("../assets/ok/discarded_expressions.mojo"),
        &["places", "values", "main"],
    );
}

/// A call through a function value takes the defaults, and names the
/// keywords, of the function its type holds.
#[test]
fn emits_function_value_defaults() {
    emits(
        include_str!("../assets/ok/function_value_declared_defaults.mojo"),
        &[
            "generic",
            "nested",
            "conditional",
            "looped",
            "annotated",
            "main",
        ],
    );
    emits(
        include_str!("../assets/ok/evaluated_default_argument.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/instance_method_value.mojo"),
        &["S.via_self", "main"],
    );
}

/// Calls unpacking packs among their arguments: forwarded whole, an owned
/// one rebuilt for its callee's trait, and concatenated with places,
/// temporaries, and register-passable parameters; through a method, a
/// `mut self` one, a static one, a trait bound, and a nested `def`; and out
/// of a capture.
const SPREADS: &str = r#"
struct Counted(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def show[*Ts: Writable](self, *args: *Ts, end: String = "\n"):
        print(args.__len__(), self.n, end=end)

    def put[*Ts: Writable](mut self, k: Int, *args: *Ts) raises -> Int:
        self.n += k + args.__len__()
        if k == 9:
            raise Error("nine")
        return self.n

    @staticmethod
    def total[*Ts: Writable](k: Int, *args: *Ts) -> Int:
        return k + args.__len__()

    def relay[*Ts: Writable](mut self, *args: *Ts) raises:
        self.show(*args)
        self.show("<", *args, ">", end="!\n")
        print(self.put(1, *args), self.put(3, 0, *args))
        print(Self.total(1, *args), Counted.total(1, *args, 2))


trait Shower:
    def show[*Ts: Writable](self, *args: *Ts):
        ...


struct Pair(Movable):
    var a: String
    var b: String

    def __init__(out self):
        self.a = "a"
        self.b = "b"


def show[*Ts: Writable](*args: *Ts, sep: String = " "):
    print(args.__len__(), end=sep)


def lone[*Ts: Writable](*args: *Ts):
    show(*args)
    show(*args, sep="|")


def ends[*Ts: Writable](n: Int, *args: *Ts):
    var p = Pair()
    show(n, *args)
    show(p.a, *args, String("t") + p.b, n, *args, sep=",")


def bound[T: Shower, *Ts: Writable](shower: T, *args: *Ts):
    shower.show(*args)
    shower.show(1, *args, "z")


def nested[*Ts: Writable](*args: *Ts) -> Int:
    var base = 100

    def count[*Us: Writable](k: Int, *xs: *Us) {var base} -> Int:
        return base + k + xs.__len__()

    return count(1, *args) + count(1, 2, *args)


def captured[*Ts: Writable](*args: *Ts):
    def held() {imm}:
        show(*args)
        show(0, *args)

    held()


def take[*Ts: Movable & Deinitable](var *args: *Ts) -> Int:
    return args.__len__()


def same[*Ts: Movable & Deinitable](var *args: *Ts) -> Int:
    return take(*args^)


def refined[*Ts: Movable & Deinitable & Writable](var *args: *Ts) -> Int:
    return take(*args^)


def boxed[*Ts: Movable & Deinitable & Copyable](var *args: *Ts):
    var t = Tuple(*args^)
    _ = t^


def main() raises:
    var counted = Counted(1)
    counted.relay(1, "a")
    lone(1, "a")
    ends(4, "s")
    print(nested(1, "b"))
    captured(1, "b")
    print(same(1), refined("x", 2))
    boxed(1, 2)
"#;

#[test]
fn emits_spread_arguments() {
    emits(
        SPREADS,
        &[
            "Counted.relay",
            "lone",
            "ends",
            "bound",
            "nested",
            "captured",
            "captured$held$__storage.held",
            "same",
            "refined",
            "boxed",
        ],
    );
    emits(
        include_str!("../assets/ok/pack_concat_call.mojo"),
        &["total_with_ends"],
    );
    emits(
        include_str!("../assets/ok/static_method_pack_spread.mojo"),
        &["fwd", "outer"],
    );
}

/// Calls collecting `**kwargs`: beside defaults, a positional collector, and
/// a pack; of consumed, converted, and temporary values; forwarded whole;
/// and through a method, a static one, an initializer, a trait bound with
/// and without a filled default, a closure, and a protected region.
const KEYWORD_COLLECTORS: &str = r#"
struct Tally(Movable):
    var base: Int

    def __init__(out self, base: Int):
        self.base = base

    def __init__(out self, var **opts: Int):
        self.base = len(opts)

    def add(mut self, first: Int, *rest: Int, var **named: Int) -> Int:
        self.base += first + len(rest) + len(named)
        return self.base

    @staticmethod
    def count(a: Int = 5, var **kw: String) -> Int:
        return a + len(kw)

    def eat(deinit self, var **kw: Int) raises -> Int:
        if len(kw) == 2:
            raise Error("two")
        return self.base + len(kw)

    def forward(mut self, var **kw: Int) -> Int:
        return self.add(1, 2, **kw^)


trait Opt:
    def options(self, var **opts: Int) -> Int:
        ...

    def more(self, k: Int = 3, var **opts: Int) -> Int:
        return k + len(opts)


struct O(Opt):
    def __init__(out self):
        pass

    def options(self, var **o: Int) -> Int:
        return len(o) * 2


def ints(var **kwargs: Int) -> Int:
    return len(kwargs)


def mixed(a: Int, b: Int = 7, var **kwargs: Int) raises -> Int:
    return a * 100 + b * 10 + len(kwargs)


def texts(var **kw: String) -> Int:
    return len(kw)


def generic[T: Copyable & Deinitable](var **kw: T) -> Int:
    return len(kw)


def both(first: Int, *rest: Int, k: Int = 9, var **kw: Int) -> Int:
    return first + len(rest) + k + len(kw)


def show[*Ts: Writable](*args: *Ts, sep: String = " ", var **kw: Int) -> Int:
    return args.__len__() + len(kw)


def effect(tag: String, n: Int) -> Int:
    print("eval", tag)
    return n


def written() raises -> Int:
    var t = String("t")
    var n = ints() + ints(a=1, b=2) + generic(a=1) + generic(s=String("x"))
    n += mixed(x=effect("x", 1), b=effect("b", 2), a=effect("a", 3), y=4)
    var u = t + "?"
    n += texts(p=t, q=t + "!", r="lit", s=u^)
    return n + mixed(ints(a=1), u=ints(b=2, c=3)) + both(1, 2, 3, z=4)


def relayed(var **kw: Int) raises -> Int:
    return mixed(1, **kw^)


def spread[*Ts: Writable](*args: *Ts, var **kw: Int) -> Int:
    return show(*args, a=1) + show(0, *args, sep="-", b=2) + show(*args, **kw^)


def members() raises -> Int:
    var t = Tally(a=1, b=2)
    var n = t.add(1) + t.add(1, 2, 3, z=4) + t.add(first=2, k=3)
    n += Tally.count(x="1") + Tally.count(2, y=String("b"), z="c")
    return n + Tally(3).eat(a=1) + Tally(p=1).eat() + t^.eat(q=1)


def through[T: Opt](t: T, var **kw: Int) -> Int:
    return t.options(a=1) + t.more(z=1) + t.more(4, y=1) + t.options(**kw^)


def closures(k: Int) raises -> Int:
    def c(var **kw: String) {var k} -> Int:
        return k + len(kw)

    var d = c
    return c(a="x") + c.__call__(b=String("y"), c="z") + d(p="q")


def caught(n: Int) -> Int:
    try:
        for i in range(n):
            if i == 2:
                return mixed(1, a2=mixed(i, q=2))
            _ = mixed(i, k=i)
        return 0
    except e:
        return ints(z=1)
    finally:
        print(ints(f=1, g=2))


def main() raises:
    print(written(), relayed(a=1), spread(1, "a", p=1), members())
    print(through(O(), a=1), closures(3), caught(3))
    var t = Tally(1)
    print(t.forward(u=1))
"#;

#[test]
fn emits_keyword_collectors() {
    emits(
        KEYWORD_COLLECTORS,
        &[
            "written",
            "relayed",
            "spread",
            "members",
            "through",
            "closures",
            "caught",
            "Tally.forward",
            "main",
        ],
    );
    emits(
        include_str!("../assets/ok/trait_default_wrapper_conventions.mojo"),
        &["S.options"],
    );
    for source in [
        include_str!("../assets/ok/closure_storage_call_collectors.mojo"),
        include_str!("../assets/ok/function_typed_kwargs.mojo"),
    ] {
        emits(source, &["main"]);
    }
}

#[test]
fn emits_keywords_through_function_values() {
    emits(
        include_str!("../assets/ok/kwargs_through_function_values.mojo"),
        &[
            "held",
            "passed",
            "named",
            "relayed",
            "compile_time",
            "bound",
            "bound_named",
            "bound_generic",
            "scaled",
            "main",
        ],
    );
}

/// A call through a function value gathers the arguments its type's
/// collectors take.
#[test]
fn emits_collectors_through_function_values() {
    emits(
        include_str!("../assets/ok/variadic_function_value.mojo"),
        &[
            "held", "assigned", "borrowed", "owned", "keywords", "defaults", "caught", "members",
            "generic", "chosen", "closures", "main",
        ],
    );
}

#[test]
fn emits_nested_functions() {
    let source = r"
def outer(x: Int) -> Int:
    def inner(y: Int) -> Int:
        return y + 1

    return inner(x)


def held() -> Int:
    def inner(y: Int) -> Int:
        return y * 2

    var g = inner
    _ = g
    return 3


def bracket() -> Int:
    def pick[n: Int](y: Int) -> Int:
        return y + n

    var f = pick[2]
    _ = f
    return pick[3](4)


def thin() -> Int:
    var f = lambda (x: Int) -> Int: x + 1
    _ = f
    return 5


def main():
    print(outer(1), held(), bracket(), thin())
";
    let lambda = emitted_names(&compile(source))
        .into_iter()
        .find(|name| name.starts_with("thin$$lambda$"))
        .expect("the lambda is lifted");
    emits(
        source,
        &[
            "outer",
            "outer$inner$ov$Int",
            "held",
            "held$inner$ov$Int",
            "bracket",
            "bracket$pick$ov$Int",
            "thin",
            &lambda,
        ],
    );
}

#[test]
fn emits_closures_where_declared() {
    emits(
        include_str!("../assets/ok/comptime_for_nested_sibling_call_instances.mojo"),
        &[
            "deeper$top$ov$Arr$V$$module$std$builtin$$stubs$paramfor$next$value$$$module$std$range$$ZeroStartingRange$DType$int$$$$iter$$$$1$Int",
            "deeper$mid$ov$Arr$V$$module$std$builtin$$stubs$paramfor$next$value$$$module$std$range$$ZeroStartingRange$DType$int$$$$iter$$$$1$Int",
            "deeper$leaf$ov$Arr$V$$module$std$builtin$$stubs$paramfor$next$value$$$module$std$range$$ZeroStartingRange$DType$int$$$$iter$$$$1$Int",
            "generic_param$mid$ov$Arr$Vn$$$$$module$std$builtin$$stubs$paramfor$next$value$$$module$std$range$$ZeroStartingRange$DType$int$$$$iter$$Int",
        ],
    );
    emits(
        include_str!("../assets/ok/nested_callable_symbol_enclosing_binders.mojo"),
        &["mixed", "mixed$k$ov$", "pack$k$ov$"],
    );
    emits(
        include_str!("../assets/ok/comptime_if_nested_def_call.mojo"),
        &[
            "Box.run",
            "Box.run$helper$ov$U$Copyable",
            "outer$inside$ov$U$Copyable",
            "main$inner$ov$U$Copyable",
        ],
    );
    emits(
        include_str!("../assets/ok/thin_nested_def_reads_value_parameter.mojo"),
        &[
            "nested$middle$ov$",
            "nested$middle$ov$$inner$ov$",
            "Holder.get$inner$ov$",
        ],
    );
    emits(
        include_str!("../assets/ok/nested_callable_parameter_symbol.mojo"),
        &["main", "main$seven$ov$", "outer$step$ov$Int"],
    );
}

#[test]
fn emits_closure_storage() {
    emits(
        include_str!("../assets/ok/closure_storage_values.mojo"),
        &[
            "bound_and_passed",
            "stored",
            "lambda_locals",
            "mutated",
            "transferred",
            "copied",
            "main",
        ],
    );
    emits(
        include_str!("../assets/ok/capturing_lambda_storage.mojo"),
        &[
            "scalar", "text", "appended", "moved", "generic", "unrolled", "branch", "inside",
            "main",
        ],
    );
    emits(
        include_str!("../assets/ok/closure_storage_call_method.mojo"),
        &["main"],
    );
}

#[test]
fn emits_captures_of_calls() {
    let source = r#"
def apply[F: def(Int) -> Int](f: F, a: Int) -> Int:
    return f(a)


struct Box(Copyable, Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def run[F: def(Int) -> Int](self, f: F) -> Int:
        return f(self.n)

    @staticmethod
    def stat[F: def(Int) -> Int](f: F, x: Int) -> Int:
        return f(x)


def unread(a: Int, var b: String, mut c: List[Int]) -> Int:
    def f(x: Int, y: Int = 2, *, z: Int = 3) {a, var b, mut c} -> Int:
        c.append(x)
        return x + y + z + a + b.byte_length()

    return f(1) + f(1, 5) + f(1, z=7) + f(z=1, x=2)


def collected(k: Int) -> Int:
    def total(*xs: Int) {k} -> Int:
        var t = k
        for x in xs:
            t += x
        return t

    return total(1, 2, 3) + total()


def chained() -> Int:
    var y = 1
    var s = String("abc")

    def inner(x: Int) {mut y} -> Int:
        y += x
        return y

    def outer(x: Int) {inner, s} -> Int:
        return inner(x) + s.byte_length()

    var r = outer(2) + inner(1)
    return r + y


def passed() -> Int:
    var y = 10
    var s = String("abcd")

    def inner(x: Int) {y, s} -> Int:
        return x + y + s.byte_length()

    var b = Box(3)
    var o = b.run(inner) + Box.stat(inner, 4) + b.stat(inner, 5)
    o += apply(inner, 1)

    def moved(x: Int) {var s^} -> Int:
        return x + s.byte_length()

    o += b.run(moved)
    o += b.run(lambda (x: Int) {y} -> Int: x * y)
    return o


def refs(mut l: List[Int]) -> Int:
    var t = 0
    for ref x in l:
        def add() {mut x, mut t}:
            x += 1
            t += x

        add()
        add()
    ref first = l[0]

    def peek() {first} -> Int:
        return first

    return t + peek()


def main():
    pass
"#;
    emits(
        source,
        &["unread", "collected", "chained", "passed", "refs"],
    );
    let source = r#"
struct Cell(ImplicitlyCopyable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __contains__[F: def(Int) -> Bool](self, f: F) -> Bool:
        return f(self.n)

    def __add__[F: def(Int) -> Int](self, f: F) -> Int:
        return f(self.n)

    def __iadd__[F: def(Int) -> Int](mut self, f: F):
        self.n += f(self.n)

    def __getitem__[F: def(Int) -> Int](self, f: F) -> Int:
        return f(self.n)


def apply[F: def(Int) -> Int](f: F, a: Int) -> Int:
    return f(a)


def ops() -> Int:
    var y = 3
    var s = String("ab")

    def f(x: Int) {y, s} -> Int:
        return x + y + s.byte_length()

    def t(x: Int) {y} -> Bool:
        return x == y

    var c = Cell(3)
    var r = c + f
    c += f
    r += c[f]
    if t in c:
        r += 100
    if t not in c:
        r += 1000
    return r


def held() -> Int:
    var y = 3
    var s = String("ab")

    def f(x: Int) {var y, var s} -> Int:
        return x + y + s.byte_length()

    var l = [f, f]
    l[0] = f
    var g = f if y > 2 else l[1]
    var o = Optional(f)
    return l[0](1) + g(2) + o.value()(3) + (lambda (x: Int = 4) {var s} -> Int: x + s.byte_length())()

def main():
    pass
"#;
    emits(source, &["ops", "held"]);
}

#[test]
fn emits_inflated_functions() {
    let fixtures: [(&str, &[&str]); 12] = [
        (
            include_str!("../assets/ok/callable_bound_inflated_function.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/callable_bound_function_value_address.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/callable_contract_forwarded_pack_element.mojo"),
            &["through_function", "through_tuple"],
        ),
        (
            include_str!("../assets/ok/nested_callable_parameter_symbol.mojo"),
            &["outer"],
        ),
        (
            include_str!("../assets/ok/pointer_address_builtins.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/variant_init_with_constructor.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/generic_def_bracket_function_value.mojo"),
            &["main", "nested"],
        ),
        (
            include_str!("../assets/ok/generic_lambda_callable_bound_argument.mojo"),
            &["main", "outer"],
        ),
        (
            include_str!("../assets/ok/lambda_generic_comptime.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/optional_owning_api.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/variant_owning_api.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/bound_call_storage_receiver_address.mojo"),
            &["main"],
        ),
    ];
    for (source, bodies) in fixtures {
        emits(source, bodies);
    }
    let source = r#"
def dbl(x: Int) -> Int:
    return x * 2

struct S:
    @staticmethod
    def triple(x: Int) -> Int:
        return x * 3

def owned[F: ImplicitlyCopyable & def(Int) -> Int](var f: F, x: Int) -> Int:
    return f(x)

def keyed[F: def(Int) -> Int](x: Int, *, f: F) -> Int:
    return f(x)

def first[F: def(Int) -> Int](f: F, *rest: Int) -> Int:
    return f(rest[0])

def fail[F: def(Int) -> Int](f: F, x: Int) raises -> Int:
    if x > 5:
        raise Error("big")
    return f(x)

def passed() raises -> Int:
    var total = owned(dbl, 4) + keyed(f=S.triple, x=5)
    while first(dbl, total, 2) < 60:
        total = fail(S.triple, 1) + total
    return total

def chosen(c: Bool) -> Int:
    return first(dbl, 1) if c else first(S.triple, 1)

def main():
    pass
"#;
    emits(source, &["passed", "chosen"]);
}

#[test]
fn emits_closure_storage_methods() {
    emits(
        include_str!("../assets/ok/closure_storage_values.mojo"),
        &["stored$a$__storage.a"],
    );
    emits(
        include_str!("../assets/ok/nested_def_capture_storage.mojo"),
        &[
            "copied$inc$__storage.inc",
            "copied$twice$__storage.twice",
            "referenced$get$__storage.get",
            "moved$tag$__storage.tag",
            "mutated$get$__storage.get",
            "generic_body$scaled$__storage.scaled",
            "generic_body$sum$__storage.sum",
        ],
    );
    let source = r#"
@fieldwise_init
struct Noisy(Movable):
    var tag: Int
    var name: String

    def __deinit__(deinit self):
        print("del", self.tag)


@fieldwise_init
struct Box(Copyable, Movable):
    var n: Int
    var items: List[Int]

    def total(self, k: Int) -> Int:
        def add(x: Int) {self, k} -> Int:
            return self.n + self.items[0] + x + k

        return add(1) + add(2)

    def grow(mut self):
        def push(x: Int) {mut self}:
            self.items.append(x)
            self.n += x

        push(4)
        push(5)


def defaults(k: Int) -> Int:
    var s = String("abc")

    def f(x: Int, y: Int = 2, *, z: Int = len([1, 2, 3])) {s, k} -> Int:
        return x + y * z + k + s.byte_length()

    return f(1) + f(1, 3) + f(2, z=5)


def moves() -> Int:
    var n = Noisy(3, "three")
    var xs: List[Int] = [1, 2]

    def use(x: Int) {var n^, var xs^} -> Int:
        n.tag += x
        xs.append(x)
        return n.tag + len(xs) + n.name.byte_length()

    return use(1) * 100 + use(2)


def borrowed(mut xs: List[Int]) -> Int:
    var t = 0
    ref first = xs[0]

    def bump(i: Int) {mut first, mut t} -> Int:
        first += 1
        t += first + i
        return t

    return bump(1) + bump(1)


def deep(k: Int) -> Int:
    var y = 1
    var s = String("q")

    def outer(x: Int) {mut y, s, k} -> Int:
        var z = x * 2

        def inner(w: Int) {mut y, s, z} -> Int:
            y += w

            def leaf() {y, z, s} -> Int:
                return y + z + s.byte_length()

            return leaf() + leaf()

        var g = lambda (a: Int) {z, k} -> Int: a + z + k
        return inner(x) + inner(1) + g(3)

    return outer(2) + outer(3) + y


def main():
    pass
"#;
    emits(
        source,
        &[
            "Box.total$add$__storage.add",
            "Box.grow$push$__storage.push",
            "$default$defaults$f$__storage.f$z",
            "defaults$f$__storage.f",
            "moves$use$__storage.use",
            "borrowed$bump$__storage.bump",
            "deep$outer$__storage.outer",
            "deep$outer$ov$Int$inner$__storage.inner",
            "deep$outer$ov$Int$inner$ov$Int$leaf$__storage.leaf",
        ],
    );
}

#[test]
fn emits_captured_siblings() {
    let source = r#"
def copied() -> Int:
    var y = 10

    def inner(x: Int) {var y} -> Int:
        return x + y

    def outer(x: Int) {var inner} -> Int:
        var g = inner
        var l = [inner, g]
        return g(x) + l[0](x)

    y = 3
    return outer(1) + inner(2)


def bracket() -> Int:
    var y = 10

    def scaled[k: Int](x: Int) {var y} -> Int:
        return x * k + y

    def outer(x: Int) {scaled} -> Int:
        return scaled[2](x) + scaled[3](x)

    return outer(1)


def mutating() -> Int:
    var y = 1

    def step() {mut y} -> Int:
        y += 1
        return y

    def twice() {step} -> Int:
        var a = step()
        return a + step()

    var r = twice()
    return r + y


def closures(k: Int) -> Int:
    var t = 0
    comptime for i in range(2):
        def add(x: Int) {mut t, k}:
            t += x * k

        add(2)
        add(3)
    return t


def collected(k: Int) -> Int:
    var s = String("ab")

    def total(*xs: Int) {k, s} -> Int:
        var t = k + s.byte_length()
        for x in xs:
            t += x
        return t

    return total(1, 2, 3) + total()


def conditional(flag: Bool) -> Int:
    var s = String("hello")

    def f(x: Int) {s, flag} -> Int:
        var t = s if flag else String("no")
        while t.byte_length() < x:
            t += "."
        return t.byte_length() if flag and x > 2 else -x

    return f(8) + f(1)


def main():
    pass
"#;
    emits(
        source,
        &[
            "copied$inner$__storage.inner",
            "copied$outer$__storage.outer",
            "bracket$outer$__storage.outer",
            "mutating$twice$__storage.twice",
            "closures$add$__storage.add",
            "collected$total$__storage.total",
            "conditional$f$__storage.f",
        ],
    );
}

/// A storage declaring its enclosing binders as its own moves every
/// reference to them, in its method and in each function lifted under it:
/// value types, compile-time arguments and expressions, a `comptime for`'s
/// sequence, and a parameter such a binder types.
#[test]
fn emits_moved_storage_binders() {
    emits(
        include_str!("../assets/ok/nested_callable_symbol_scopes.mojo"),
        &["in_closure$cl$__storage.cl", "in_closure$cl$ov$$inner$ov$"],
    );
    emits(
        include_str!("../assets/ok/closure_storage_method_binders.mojo"),
        &[
            "generic_frame$body$__storage.body",
            "callable_frame$body$__storage.body",
            "type_frame$show$__storage.show",
            "loop_frame$step$__storage.step",
            "def_value$body$__storage.body",
        ],
    );
    let source = r#"
from std.utils import Variant


trait Shape:
    def area(self) -> Int: ...


@fieldwise_init
struct Pair[A: Copyable & Deinitable, B: Copyable & Deinitable](Copyable):
    var a: Self.A
    var b: Self.B

    def first(self) -> Self.A:
        return self.a.copy()

    def pick[k: Int](self) -> Int:
        def go(x: Int) {self} -> Int:
            comptime j = k + 1
            comptime if k > 2:
                return x + j
            else:
                return x * j

        return go(3)


def size[T: Shape & Copyable & Deinitable, n: Int](t: T) -> Int:
    var total = 0

    def add(k: Int) {mut total, t}:
        comptime for i in range(n):
            total += t.area() * i + k
        comptime m = n * 2
        total += m

    add(1)
    return total


def deep[T: Copyable & Deinitable, n: Int](t: T) -> Int:
    var c = n
    var xs = List[T]()

    def outer(x: Int) {mut c, t, mut xs} -> Int:
        var held = Pair[T, Int](t.copy(), n)
        xs.append(held.first())

        def inner[m: Int](y: Int) {mut c, held} -> Int:
            def leaf() {c, held} -> Int:
                return c + held.b + m + n

            c += y
            return leaf() + m

        def plain[U: Copyable & Deinitable](u: U, w: T) -> Pair[U, T]:
            return Pair[U, T](u.copy(), w.copy())

        return inner[2](plain(x, t).a) + inner[n](x)

    return outer(1) + len(xs)


def called[T: Copyable & Deinitable, F: def(T) -> Int](f: F, t: T) -> Int:
    var k = 2

    def go(u: T) {f, k} -> Int:
        def twice(v: T) {f} -> Int:
            return f(v) * 2

        return f(u) + k + twice(u)

    return go(t)


def variants[T: Copyable & Deinitable](t: T) -> Int:
    def go() {t} -> Int:
        var v = Variant[Int, T](t.copy())
        if v.isa[T]():
            var g = v[T].copy()
            var l = [g^, t.copy()]
            return len(l)
        return 0

    return go()


def raising[T: Copyable & Deinitable](t: T) raises -> Int:
    var k = 1

    def go(x: Int) raises {t, mut k} -> T:
        if x > 1:
            raise Error("big")
        k += x
        return t.copy()

    _ = go(1)
    return k


def lane[n: SIMDLength](v: SIMD[DType.int32, n]) -> SIMD[DType.int32, n]:
    def go(w: SIMD[DType.int32, n]) {v} -> SIMD[DType.int32, n]:
        return v * w + SIMD[DType.int32, n](Int32(2))

    return go(v)


def main():
    pass
"#;
    emits(
        source,
        &[
            "Pair.pick$go$__storage.go",
            "size$add$__storage.add",
            "deep$outer$__storage.outer",
            "deep$outer$ov$Int$inner$__storage.inner",
            "deep$outer$ov$Int$inner$ov$Int$leaf$__storage.leaf",
            "deep$outer$ov$Int$plain$ov$U$Copyable$Deinitable$T$Copyable$Deinitable",
            "called$go$__storage.go",
            "called$go$ov$T$Copyable$Deinitable$twice$__storage.twice",
            "variants$go$__storage.go",
            "raising$go$__storage.go",
            "lane$go$__storage.go",
        ],
    );
}

/// The members synthesized for a closure's storage: its fieldwise
/// `__init__`, reading, taking, and storing a reference to its captures;
/// its lifecycle members, a trivially register-passable storage having
/// none; and its `__call__` witness, forwarding a `read`, `mut`, or owned
/// parameter, a `*args` pack, and a `**kwargs` dictionary, at the method's
/// own compile-time parameters, and raising its error.
#[test]
fn emits_storage_members() {
    let source = include_str!("../assets/ok/nested_def_capture_storage.mojo");
    let members = storage_members(source);
    for member in [
        "copied$inc$__storage.__init__",
        "copied$inc$__storage.__call__",
        "moved$tag$__storage.__init__",
        "moved$tag$__storage.__deinit__",
        "moved$tag$__storage.__moveinit__",
        "moved$tag$__storage.__call__",
        "generic_body$scaled$__storage.__call__",
    ] {
        assert!(members.iter().any(|name| name == member), "{member}");
    }
    emits(
        source,
        &members.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let source = r#"
@fieldwise_init
struct Noisy(Movable):
    var tag: Int

    def __deinit__(deinit self):
        print("del", self.tag)


@fieldwise_init
struct Handle(ImplicitlyCopyable, RegisterPassable):
    var n: Int

    def __init__(out self, *, copy: Self):
        self.n = copy.n + 1


@fieldwise_init
struct Box(Copyable, Movable):
    var n: Int
    var items: List[Int]

    def total(self, k: Int) -> Int:
        def add(x: Int) {self, k} -> Int:
            return self.n + self.items[0] + x + k

        return add(1) + add(2)

    def owned(var self) -> Int:
        def add(x: Int) {var self^} -> Int:
            return self.n + x

        return add(1)


def apply[F: def(Int) -> Int](f: F, a: Int) -> Int:
    return f(a)


def owns() -> Int:
    var n = Noisy(3)
    var h = Handle(4)

    def use(x: Int) {var n^, var h} -> Int:
        n.tag += x
        return n.tag + h.n

    def small(x: Int) {var h} -> Int:
        return h.n + x

    return use(1) + apply(use, 2) + small(1) + small.__call__(2)


def collected(k: Int) raises -> Int:
    var s = String("ab")

    def total(*xs: Int, y: Int = 3) raises {k, s} -> Int:
        var t = k + y + s.byte_length()
        for x in xs:
            t += x
        if t > 1000:
            raise Error("big")
        return t

    def words[*Ts: Writable](*args: *Ts) {mut s} -> Int:
        s += "c"
        return len(args) + s.byte_length()

    return total(1, 2, y=5) + total() + words(1, "a")


def keyed(k: Int) raises -> Int:
    def f(x: Int, var **kw: Int) raises {k} -> Int:
        return x + k + len(kw)

    return k


def nothing(var xs: List[Int]):
    def show(s: String, var t: String, mut u: List[Int]) {xs}:
        print(s, t, len(u), len(xs))

    var u: List[Int] = [1]
    show("a", "b", u)


def generic[T: Copyable & Deinitable & Writable, n: Int](t: T) raises -> Int:
    var xs = List[T]()
    var ys = List[T]()

    def go[m: Int, U: Copyable & Deinitable](u: U, w: T, var v: T) raises {t, var ys^} -> T:
        ys.append(w.copy())
        if m > n:
            raise Error("m")
        return v^

    def inner(x: T) {t, xs} -> Int:
        def leaf() {t, xs} -> Int:
            return len(xs) + n

        return leaf() + leaf()

    return n


def lane[n: SIMDLength](v: SIMD[DType.int32, n]) -> SIMD[DType.int32, n]:
    def go(w: SIMD[DType.int32, n]) {v} -> SIMD[DType.int32, n]:
        return v * w

    return go(v)


def chained() -> Int:
    var y = 1

    def step() {mut y} -> Int:
        y += 1
        return y

    def twice() {step} -> Int:
        return step() + step()

    def held() {var step} -> Int:
        return step()

    return twice() + held() + y


def lambdas() -> Int:
    var y = 1
    var s = String("ab")
    var f = lambda (a: Int) {y, s} -> Int: a + y + s.byte_length()
    comptime for i in range(2):
        def add(x: Int) {mut y}:
            y += x * i

        add(2)
    return f(2) + y


def named(k: Int) -> Int:
    def fill(x: Int, out r: String) {k}:
        r = String(x + k)

    return fill(3).byte_length()


def main():
    pass
"#;
    let members = storage_members(source);
    for member in [
        "owns$use$__storage.__call__",
        "owns$small$__storage.__copyinit__",
        "Box.total$add$__storage.__init__",
        "keyed$f$__storage.__call__",
        "generic$go$__storage.__moveinit__",
        "generic$go$__storage.__call__",
        "lane$go$__storage.__call__",
        "chained$held$__storage.__init__",
        "named$fill$__storage.__call__",
    ] {
        assert!(members.iter().any(|name| name == member), "{member}");
    }
    emits(
        source,
        &members.iter().map(String::as_str).collect::<Vec<_>>(),
    );
}

#[test]
fn emits_synthesized_members() {
    let source = r"
@fieldwise_init
struct Pair(Copyable):
    var s: String
    var n: Int

@fieldwise_init
struct Small(TrivialRegisterPassable):
    var n: Int

def main():
    var p = Pair('a', 1)
    var q = p.copy()
    var s = Small(2)
    print(q.n, p.s, s.n)
";
    emits(
        source,
        &[
            "Pair.__init__",
            "Pair.__copyinit__",
            "Pair.__moveinit__",
            "Pair.__deinit__",
            "Small.__init__",
            "main",
        ],
    );
}

#[test]
fn emits_lifted_defaults() {
    let source = r"
struct Held[T: Copyable & Deinitable]:
    var t: Self.T
    var k: Bool

    def __init__(out self, var t: Self.T, k: Bool = Self.on()):
        self.t = t^
        self.k = k

    @staticmethod
    def on() -> Bool:
        return True

def next(n: Int) -> Int:
    return n + 1

def spelled(s: String = 'a' + String('b'), n: Int = next(3)) -> Int:
    return n

trait Asked:
    def asked(self, n: Int = next(4)) -> Int: ...

def nested() -> Int:
    def inner(x: Int = next(5)) -> Int:
        return x

    return inner()

def main():
    print(Held(1).k, spelled(), nested())
";
    emits(
        source,
        &[
            "$default$Held.__init__$k",
            "$default$spelled$s",
            "$default$spelled$n",
            "$default$Asked.asked$n",
            "$default$nested$inner$ov$Int$x",
            "nested$inner$ov$Int",
        ],
    );
    emits(
        include_str!("../assets/ok/nested_unread_enclosing_instances.mojo"),
        &["$default$defaulted$inner$__storage.inner$y"],
    );
    emits(
        include_str!("../assets/ok/evaluated_default_argument.mojo"),
        &[
            "$default$outer$inner$__storage.inner$y",
            "$default$outer$inner$__storage.inner$z",
            "outer$inner$__storage.inner",
        ],
    );
}

#[test]
fn emits_comptime_bindings_and_thunks() {
    let source = r"
struct W(Copyable):
    var n: Int

    @implicit
    def __init__(out self, n: Int):
        self.n = n

    def get(self) -> Int:
        return self.n

def next(n: Int) -> Int:
    return n + 1

def made(n: Int) -> W:
    return W(n)

comptime M = next(9)

def bound[n: Int]():
    comptime k = n
    comptime w: Int = n + 1
    comptime s: String = 's'
    print(k - 1, w, s)

def looped[n: Int]():
    comptime L = [n, n + 1]
    comptime t = (1, 2)
    comptime for i in range(n):
        comptime e = L[0]
        comptime b = next(L[1]) > n
        print(i, e, b, t[0])
    comptime if next(t[1]) > n:
        print(M)

def crossed[n: Int]() -> Int:
    comptime T = (n, 2)
    comptime U = (T[0], T[1] + 1)
    var u = materialize[U]()
    var t = comptime(T)
    return u[0] + u[1] + t[1]

def temporary[n: Int]() -> Int:
    comptime m = made(n).get()
    return m

def main():
    bound[1]()
    looped[2]()
    print(crossed[4](), temporary[5]())
";
    let names = emitted_names(&compile(source));
    let thunks: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|name| name.starts_with("$comptime$"))
        .collect();
    assert!(
        thunks.contains(&"$comptime$looped$c0"),
        "a list display is lifted"
    );
    emits(source, &thunks);
    emits(source, &["bound", "looped", "crossed", "temporary", "main"]);
}

#[test]
fn emits_inline_value_ops() {
    emits(
        include_str!("../assets/ok/mlir_pop_ops.mojo"),
        &["Lanes.splat", "Lanes.lt", "Lanes.ne", "Lanes.cast", "main"],
    );
    emits(
        include_str!("../assets/ok/mlir_index_ops.mojo"),
        &["index_ops"],
    );
    emits(
        include_str!("../assets/ok/mlir_builtin_casts.mojo"),
        &["twice", "Len.__init__", "main"],
    );
    emits(
        include_str!("../assets/ok/mlir_simd_lane_ops.mojo"),
        &[
            "Lanes.__getitem__",
            "Lanes.__setitem__",
            "Lanes.bits_and",
            "Lanes.bits_or",
            "Mask.all_set",
            "Mask.any_set",
            "Mask.select",
        ],
    );
    emits(
        include_str!("../assets/ok/mlir_fastmath_flags.mojo"),
        &["scaled", "joined", "wraps", "widened"],
    );
    emits(
        include_str!("../assets/ok/mlir_pop_max_min_bool_casts.mojo"),
        &[
            "simd_max",
            "simd_min",
            "to_bool",
            "from_bool",
            "unsigned_less",
            "unsigned_compares",
        ],
    );
    emits(include_str!("../assets/ok/mlir_pop_select.mojo"), &["pick"]);
    emits(
        include_str!("../assets/ok/mlir_pop_simd_shuffle.mojo"),
        &["gather", "swapped", "reversed4", "main"],
    );
    emits(
        include_str!("../assets/ok/mlir_pop_simd_shuffle_parameter_mask.mojo"),
        &["shuffle_list"],
    );
    emits(
        include_str!("../assets/ok/kgen_string_intrinsic_name.mojo"),
        &["count"],
    );
    emits(
        include_str!("../assets/ok/kgen_string_runtime.mojo"),
        &["size"],
    );
    emits(
        include_str!("../assets/ok/builtin_rebind_param_list.mojo"),
        &["rb"],
    );
    let source = r"
def added(i: Int, j: Int) -> Int:
    var k = __mlir_op.`index.add`(i.__mlir_index__(), j.__mlir_index__())
    var m: __mlir_type.index = __mlir_op.`index.mul`(k, k)
    return Int(mlir_value=m)

def unread(i: Int):
    __mlir_op.`index.add`(i.__mlir_index__(), i.__mlir_index__())
    _ = __mlir_op.`index.mul`(i.__mlir_index__(), i.__mlir_index__())

def main():
    unread(1)
    print(added(2, 3))
";
    emits(source, &["added", "unread", "main"]);
}

#[test]
fn emits_inline_storage_ops() {
    emits(
        include_str!("../assets/ok/mlir_op_pointer_ops.mojo"),
        &["load", "store", "address"],
    );
    emits(
        include_str!("../assets/ok/mlir_op_pointer_ops_register_passable.mojo"),
        &["load", "store", "main"],
    );
    emits(
        include_str!("../assets/ok/pointer_unsafe_bitcast_reinterpret.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/mlir_pop_array_ops.mojo"),
        &["Row.get", "Row.replaced", "filled", "main"],
    );
    emits(
        include_str!("../assets/ok/mlir_pop_array_gep.mojo"),
        &["Row.__init__", "Row._unsafe_ref", "main"],
    );
    emits(
        include_str!("../assets/ok/mlir_pop_array_generic_element.mojo"),
        &["A.__init__", "A.first"],
    );
    emits(
        include_str!("../assets/ok/mlir_pop_array_lifecycle_element.mojo"),
        &["B.__init__", "B.first", "A.__init__", "A.get", "main"],
    );
    emits(
        include_str!("../assets/ok/mlir_pop_array_operand_bits.mojo"),
        &["read_param", "generic", "generic_struct", "main"],
    );
    let source = r"
struct R(ImplicitlyCopyable, RegisterPassable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __init__(out self, *, copy: Self):
        self.x = copy.x + 100

    def __deinit__(deinit self):
        print('del', self.x)

@fieldwise_init
struct H:
    var r: R
    var n: Int

comptime Arr = __mlir_type[`!pop.array<2, `, R, `>`]

def made(x: Int) -> H:
    return H(R(x), x)

def loaded(p: Pointer[R, _]) -> Int:
    var a = __mlir_op.`pop.load`[isVolatile=False.__mlir_i1__(), isInvariant=False.__mlir_i1__(), isNonTemporal=False.__mlir_i1__()](p._mlir_value)
    _ = __mlir_op.`pop.load`[isVolatile=False.__mlir_i1__(), isInvariant=False.__mlir_i1__(), isNonTemporal=False.__mlir_i1__()](p._mlir_value)
    __mlir_op.`pop.load`[isVolatile=False.__mlir_i1__(), isInvariant=False.__mlir_i1__(), isNonTemporal=False.__mlir_i1__()](p._mlir_value)
    return a.x + __mlir_op.`pop.load`[isVolatile=False.__mlir_i1__(), isInvariant=False.__mlir_i1__(), isNonTemporal=False.__mlir_i1__()](p._mlir_value).x

def stored(p: MutPointer[R, _], h: H):
    __mlir_op.`pop.store`[isVolatile=False.__mlir_i1__(), isNonTemporal=False.__mlir_i1__()](R(5), p._mlir_value)
    __mlir_op.`pop.store`[isVolatile=False.__mlir_i1__(), isNonTemporal=False.__mlir_i1__()](h.r, p._mlir_value)

def nested_field(h: H):
    _ = __mlir_op.`pop.array.repeat`[_type=Arr](h.r)
    var a = __mlir_op.`pop.array.repeat`[_type=Arr](h.r)
    _ = a

def call_field():
    var a = __mlir_op.`pop.array.repeat`[_type=Arr](made(5).r)
    _ = a

def ref_local():
    var r = R(6)
    ref s = r
    var a = __mlir_op.`pop.array.repeat`[_type=Arr](s)
    _ = a

def element(xs: List[R]):
    var a = __mlir_op.`pop.array.repeat`[_type=Arr](xs[0])
    _ = a

def transferred(var r: R):
    var a = __mlir_op.`pop.array.repeat`[_type=Arr](r^)
    _ = a

def picked(c: Bool, r: R, s: R):
    var a = __mlir_op.`pop.array.repeat`[_type=Arr](r if c else s)
    _ = a

def unread(r: R):
    __mlir_op.`pop.array.repeat`[_type=Arr](r)
    __mlir_op.`pop.array.repeat`[_type=Arr](R(8))

def main():
    var r = R(1)
    stored(Pointer(to=r), H(R(2), 2))
    print(loaded(Pointer(to=r)))
    nested_field(made(1))
    call_field()
    ref_local()
    element([R(4)])
    transferred(R(7))
    picked(True, r, r)
    unread(r)
";
    emits(
        source,
        &[
            "loaded",
            "stored",
            "nested_field",
            "call_field",
            "ref_local",
            "element",
            "transferred",
            "picked",
            "unread",
        ],
    );
}

#[test]
fn emits_assertions_ahead_of_builtins() {
    emits(
        include_str!("../assets/ok/mlir_pop_ops.mojo"),
        &[
            "Lanes.__add__",
            "Lanes.__truediv__",
            "Lanes.__neg__",
            "Lanes.fma",
            "Lanes.__trunc__",
        ],
    );
    emits(
        include_str!("../assets/ok/simd_comparison_dunders.mojo"),
        &["mask"],
    );
    let source = r"
def add[d: DType, n: Int](a: SIMD[d, n], b: SIMD[d, n]) -> SIMD[d, n]:
    return a.fma(b, a) + b

def lanes[d: DType, n: SIMDLength](a: SIMD[d, n], b: SIMD[d, n]) -> SIMD[d, n]:
    var x = __mlir_op.`pop.max`(a._mlir_value, b._mlir_value)
    print(SIMD[d, n](mlir_value=__mlir_op.`pop.add`(x, __mlir_op.`pop.mul`(x, x))))
    __mlir_op.`pop.add`(x, x)
    _ = __mlir_op.`pop.sub`(x, x)
    return SIMD[d, n](mlir_value=__mlir_op.`pop.neg`(__mlir_op.`pop.simd.and`(x, x)))

def main():
    print(lanes(SIMD[DType.int32, 4](1, 2, 3, 4), SIMD[DType.int32, 4](5)))
";
    emits(source, &["add", "lanes", "main"]);
}

#[test]
fn emits_rebinds_of_conditional_types() {
    emits(
        include_str!("../assets/ok/conditional_type_converts_to_arm.mojo"),
        &[
            "introduce_by_argument",
            "introduce_by_return",
            "local",
            "literal",
            "Dispatch.__init__$ov$",
            "Dispatch.reset",
            "Dispatch.make",
            "Handle.new",
        ],
    );
    let source = r"
@fieldwise_init
struct Foo(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, *, copy: Self):
        self.v = copy.v

    def __deinit__(deinit self):
        print('del', self.v)

@fieldwise_init
struct Pair:
    var a: Foo
    var b: Int

def name[c: Bool](f: Foo) -> Foo if c else Int:
    comptime if c:
        return f
    else:
        return 1

def field[c: Bool](p: Pair) -> Foo if c else Int:
    comptime if c:
        return p.a
    else:
        return p.b

def moved[c: Bool](var f: Foo) -> Foo if c else Int:
    comptime if c:
        return f^
    else:
        return 2

def made(v: Int) -> Pair:
    return Pair(Foo(v), v)

def call_field[c: Bool]() -> Int if c else Foo:
    comptime if c:
        return made(9).b
    else:
        return Foo(1)

def element[c: Bool](xs: List[Pair]) -> Foo if c else Int:
    comptime if c:
        return xs[0].a
    else:
        return xs[0].b

def borrowed[c: Bool](p: Pair) -> Foo if c else Int:
    comptime if c:
        ref q = p.a
        return q
    else:
        return 1

struct Row[c: Bool](Movable):
    comptime E = Foo if Self.c else Int
    var e: Self.E

    def __init__(out self, var e: Self.E):
        self.e = e^

    def get(self) -> Foo:
        comptime assert Self.c
        return self.e

    def through(mut self, f: Foo):
        comptime assert Self.c
        self.e = f

def main():
    _ = name[True](Foo(1))
    _ = field[True](Pair(Foo(2), 3))
    _ = moved[True](Foo(4))
    print(call_field[True]())
";
    emits(
        source,
        &[
            "name",
            "field",
            "moved",
            "call_field",
            "element",
            "borrowed",
            "Row.__init__",
            "Row.get",
            "Row.through",
            "main",
        ],
    );
}

/// An operator's result carries the loans of the dunder call it is, a
/// reflected one's receiver its right operand.
#[test]
fn emits_loans_of_operator_results() {
    emits(
        include_str!("../assets/ok/operator_result_borrows_operand.mojo"),
        &[
            "plain",
            "reflected",
            "prefix",
            "over_views",
            "arguments",
            "bound_origin",
            "element",
            "iterated",
        ],
    );
    emits(
        include_str!("../assets/ok/simd_arithmetic_dunders.mojo"),
        &["scaled"],
    );
    emits(
        include_str!("../assets/ok/bound_operator_requirement_call.mojo"),
        &["arith"],
    );
    emits(
        include_str!("../assets/ok/template_method_reflected_operator.mojo"),
        &["Gauge.doubled"],
    );
    emits(
        include_str!("../assets/ok/raise_borrowed_string_parameter.mojo"),
        &["boom"],
    );
    emits(
        include_str!("../assets/ok/always_inline_nodebug_struct_calls.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/string_span_methods.mojo"),
        &["main"],
    );
}

/// A view a method returns carries its receiver's named interior into what
/// it is bound to or passed as.
#[test]
fn emits_loans_of_views() {
    emits(
        include_str!("../assets/ok/assign_interior_view_over_sibling_field.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/nominal_string_bytes_capacity.mojo"),
        &["main"],
    );
    emits(include_str!("../assets/ok/path_operations.mojo"), &["main"]);
    emits(
        include_str!("../assets/ok/string_span_equatable.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/template_method_temporary_receiver.mojo"),
        &["Shelf.trimmed", "Shelf.shout"],
    );
    emits(
        include_str!("../assets/ok/template_method_view_result_interior.mojo"),
        &["Named.trimmed_length", "Named.local_trimmed_length"],
    );
    emits(
        include_str!("../assets/ok/assign_interior_view_through_temporary.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/free_iter_function.mojo"),
        &["main"],
    );
    emits(include_str!("../assets/ok/iterator_bounds.mojo"), &["main"]);
    emits(
        include_str!("../assets/ok/nominal_string_bytes_peek_split.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/ref_clause_field_pointer_mut_binder.mojo"),
        &["main", "read_only"],
    );
    emits(
        include_str!("../assets/ok/assign_interior_view_to_other_local.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/augmented_store_copies_nothing.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/view_temporary_origins.mojo"),
        &["peek_temporaries"],
    );
    emits(
        include_str!("../assets/ok/assign_nested_call_interior_view_over_source.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/hashlib_bytes_hash.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/nominal_string_strip.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/template_def_slice_stringify.mojo"),
        &["halves"],
    );
    emits(include_str!("../assets/ok/errno_strerror.mojo"), &["main"]);
    emits(
        include_str!("../assets/ok/list_contiguous_slice_view.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/template_method_string_literal_argument.mojo"),
        &["Named.trimmed_length", "Named.local_trimmed"],
    );
    emits(
        include_str!("../assets/ok/unpack_assign_call_over_viewed_local.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/field_view_beside_field_store.mojo"),
        &["Named.dead_view", "Named.sibling", "bump", "main"],
    );
    emits(
        include_str!("../assets/ok/file_handle_roundtrip.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/nominal_string_codepoint_iter.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/string_iterators_upstream.mojo"),
        &["slices", "main"],
    );
    emits(
        include_str!("../assets/ok/nominal_string_justify_fillchar.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/span_pointer_construction.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/nominal_string_reversed_iteration.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/os_dir_operations.mojo"),
        &["_touch"],
    );
    emits(
        include_str!("../assets/ok/view_copy_at_last_use.mojo"),
        &["strip_return", "strip_assign", "through_strip"],
    );
}

/// `__get_mvalue_as_litref`, `__get_litref_as_mvalue`, and the owned and
/// uninitialized addresses, with the reference `field_ref` returns.
#[test]
fn emits_address_builtins() {
    emits(
        include_str!("../assets/ok/reflection_field_ref.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/reflection_simd_subject.mojo"),
        &["get0", "main"],
    );
    emits(
        include_str!("../assets/ok/ref_keyword_constructor_keeps_owner.mojo"),
        &["P.__init__$ov$T$AnyType$kw$to", "P.__getitem__$ov$"],
    );
    emits(
        include_str!("../assets/ok/pointer_ref_place_address_space.mojo"),
        &[
            "P.__init__$ov$T$AnyType$kw$to",
            "P.__getitem__",
            "lit_ref_space",
            "main",
        ],
    );
    emits(
        include_str!("../assets/ok/rebind_reference_across_mut_argument.mojo"),
        &["rebind_ref"],
    );
    emits(
        include_str!("../assets/ok/pointer_address_builtins.mojo"),
        &["touch", "read", "look"],
    );
    emits(
        include_str!("../assets/ok/mlir_op_pointer_ops.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/pointer_uninit_lvalue.mojo"),
        &["heap", "main"],
    );
    emits(
        include_str!("../assets/ok/lit_ref_of_reference_result.mojo"),
        &["Holder.__init__", "first"],
    );
    emits(
        include_str!("../assets/ok/lit_ref_struct_field_initializer.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/origin_binder_ref_result_keeps_pointer_source.mojo"),
        &["read_lit", "lit_ref_result"],
    );
    emits(
        include_str!("../assets/ok/pointer_mlir_values.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/reflection_field_ref_generic.mojo"),
        &["Q.bump", "total", "Pair.bump"],
    );
    emits(
        include_str!("../assets/ok/address_of_reference_result.mojo"),
        &["through", "fields", "pairs", "main"],
    );
}

/// The loans of a borrow whose place a subscript or a call's reference
/// reaches, which are the storage its origins name: a pointer's, a view
/// conversion's, a slice's, a loop's, and what an element lends a method's
/// view.
#[test]
fn emits_borrows_of_an_elements_fields() {
    emits(
        include_str!("../assets/ok/element_field_borrow_evaluates_index_once.mojo"),
        &["pointers", "views", "loops", "main"],
    );
    emits(
        include_str!("../assets/ok/pointer_field_adapter_from_reborrow.mojo"),
        &["Holder.head"],
    );
    emits(
        include_str!("../assets/ok/pointer_unsafe_bitcast_layout.mojo"),
        &["mutable_views"],
    );
    emits(
        include_str!("../assets/ok/list_element_view_method_result.mojo"),
        &["Bag.mark", "main"],
    );
    emits(
        include_str!("../assets/ok/dict_value_view_second_lookup.mojo"),
        &["main"],
    );
}

/// A place below a temporary the check materialized stores it first, read,
/// written, or unpacked.
#[test]
fn emits_places_of_materialized_temporaries() {
    emits(
        include_str!("../assets/ok/reference_read_owner_dies_at_call_setup.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/destructure_through_references.mojo"),
        &["through_temporary"],
    );
    for source in [
        include_str!("../assets/ok/call_result_pointer_field_read.mojo"),
        include_str!("../assets/ok/call_result_pointer_field_chain_write.mojo"),
        include_str!("../assets/ok/method_result_pointer_field_write.mojo"),
        include_str!("../assets/ok/pointer_field_deref_field_store_shapes.mojo"),
        include_str!("../assets/ok/self_call_construction.mojo"),
    ] {
        emits(source, &["main"]);
    }
}

/// A by-address `read` of a value a place already holds lends that place: a
/// borrowing conversion's slot, a field of a temporary, or a walrus's
/// destination.
#[test]
fn emits_places_lent_by_address() {
    emits(
        include_str!("../assets/ok/conversion_result_used_in_its_slot.mojo"),
        &["named_source", "temporary_source", "fields", "main"],
    );
    emits(
        include_str!("../assets/ok/rebind_place_projection.mojo"),
        &["show", "S.describe"],
    );
    emits(
        include_str!("../assets/ok/generic_struct_template_reach.mojo"),
        &["Outer.fresh"],
    );
    emits(
        include_str!("../assets/ok/template_method_defaulted_argument.mojo"),
        &["Tag.joined"],
    );
    emits(
        include_str!("../assets/ok/list_element_view_method_result.mojo"),
        &["Bag.joined"],
    );
    emits(
        include_str!("../assets/ok/os_dir_operations.mojo"),
        &["_random_digits"],
    );
    for source in [
        include_str!("../assets/ok/augmented_lambda_value.mojo"),
        include_str!("../assets/ok/walrus_reference_destination.mojo"),
        include_str!("../assets/ok/string_iadd_view_operand.mojo"),
        include_str!("../assets/ok/temporary_field_receiver_borrows_temporary.mojo"),
    ] {
        emits(source, &["main"]);
    }
}

/// A `ref` binding of a field below an interior reference, and one a
/// `return` forwards through its own handle.
#[test]
fn emits_bindings_of_interior_references() {
    emits(
        include_str!("../assets/ok/ref_field_of_interior_reference.mojo"),
        &["show", "main"],
    );
    emits(
        include_str!("../assets/ok/match_sequence_element_struct_pattern.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/template_method_reference_local.mojo"),
        &["Shelf.peek"],
    );
}

/// Bodies over operands an entry's own label once refused: a place read by
/// address that no reference reaches; a compile-time call read in place; a
/// parameter constant and a transfer as statements; a built-in `.copy()`; a
/// transfer of a lambda and of a rebound place; a rebound receiver; a view
/// conversion of an element or a call's result; a copy construction from a
/// temporary; and a folded mixed literal.
#[test]
fn emits_operands_without_a_simple_place() {
    for (fixture, bodies) in [
        (
            include_str!("../assets/ok/pointer_place_address.mojo"),
            &["main"][..],
        ),
        (
            include_str!("../assets/ok/forwarded_capturing_callable_parameter.mojo"),
            &["outer", "Runner.apply"],
        ),
        (
            include_str!("../assets/ok/type_pack_runtime_read.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/typelist_of_alias.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/simd_non_power_of_two_width.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/discarded_transfer_destroyed_in_place.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/pointer_declared_casts.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/transfer_after_closing_paren.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/conditional_type_converts_to_arm.mojo"),
            &["eliminate_by_argument"],
        ),
        (
            include_str!("../assets/ok/conditional_type_comptime_if_refines.mojo"),
            &["subscripted", "TrivialDispatch.call"],
        ),
        (
            include_str!("../assets/ok/string_element_view_conversion.mojo"),
            &["join", "first", "main"],
        ),
        (
            include_str!("../assets/ok/tuple_elements_passed_mut.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/reference_result_view_conversion.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/copy_construction_synthesized.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/type_param_copy_construction.mojo"),
            &["main"],
        ),
        (
            include_str!("../assets/ok/comptime_int_float_literal_mix.mojo"),
            &["half", "main"],
        ),
    ] {
        emits(fixture, bodies);
    }
}

/// A copy construction whose source is an `@implicit` conversion or a
/// call's result, of a declared type and of a type parameter.
#[test]
fn emits_copy_constructions_from_temporaries() {
    emits(
        r"
struct P(Copyable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __init__(out self, *, copy: Self):
        self.x = copy.x


struct Wrapped(Copyable):
    var p: P

    def __init__(out self, *, copy: Self):
        self.p = copy.p.copy()

    @implicit
    def __init__(out self, p: P):
        self.p = p.copy()


def converted(p: P) -> Int:
    var t = Wrapped(copy=Wrapped(p))
    return t.p.x


def generic[T: Copyable & Deinitable](p: T) -> T:
    return T(copy=p.copy())


def main():
    var p = P(1)
    print(converted(p), generic(p).x)
",
        &["converted", "generic", "main"],
    );
}

/// An index an accessor takes by `mut` is passed as its place, which each
/// accessor addresses or reads for itself.
#[test]
fn emits_indexes_taken_by_mut() {
    emits(
        include_str!("../assets/ok/subscript_index_taken_by_mut.mojo"),
        &[
            "places",
            "elements",
            "keys",
            "converted",
            "receiver",
            "main",
        ],
    );
}

/// A field of a value walrus's result, read under an operator, compared,
/// and over a method returning a reference.
#[test]
fn emits_fields_of_value_walruses() {
    emits(
        r"
@fieldwise_init
struct R(TrivialRegisterPassable):
    var x: Int
    var b: Bool


struct Box:
    var r: R

    def __init__(out self):
        self.r = R(5, True)

    def reg(self) -> ref[self.r] R:
        return self.r


def ref_field(b: Box) -> Int:
    var t = R(9, True)
    return (t := b.reg()).x


def op_field(r: R) -> Int:
    var t = R(9, True)
    return (t := r).x + 1


def cmp_field(r: R) -> Bool:
    var t = R(9, True)
    return (t := r).x < 1


def main():
    print(ref_field(Box()), op_field(R(1, True)), cmp_field(R(1, True)))
",
        &["ref_field", "op_field", "cmp_field"],
    );
}

/// A walrus stores once where it is written, and yields the value stored or
/// its destination.
#[test]
fn emits_walruses() {
    emits(
        include_str!("../assets/ok/walrus_destination_borrowed.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/walrus_place_targets.mojo"),
        &["P.bump", "main"],
    );
    emits(
        include_str!("../assets/ok/walrus_operand_order.mojo"),
        &["main"],
    );
    // A written-back subscript evaluates its index's walrus once, for both
    // accessors.
    emits(
        r"
struct P(Copyable, Movable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def bump(mut self, n: Int):
        self.x += n


struct S(Movable):
    var a: P

    def __init__(out self):
        self.a = P(1)

    def __getitem__(self, i: Int) -> P:
        return self.a.copy()

    def __setitem__(mut self, i: Int, var v: P):
        self.a = v^


def main():
    var s = S()
    var k = 0
    s[(k := 1)].bump(k)
    print(s.a.x, k)
",
        &["main"],
    );
}

/// References into a temporary's storage as by-value, borrowed, owned, and
/// gathered arguments, and as the indexes a keyword subscript takes.
const TEMPORARY_REFERENCES: &str = r#"
struct Box(Copyable, Writable):
    var x: Int
    var b: Bool
    var s: String

    def __init__(out self, x: Int):
        self.x = x
        self.b = x > 1
        self.s = String(x)

    def get(ref self) -> ref[self.x] Int:
        return self.x

    def flag(ref self) -> ref[self.b] Bool:
        return self.b

    def name(ref self) -> ref[self.s] String:
        return self.s

    def me(ref self) -> ref[self] Self:
        return self

    def __getitem__(self, *, i: Int) -> Int:
        return self.x + i

    def __getitem__(ref self, k: Int, *, t: String) -> ref[self.x] Int:
        return self.x


@fieldwise_init
struct Reg(TrivialRegisterPassable, Writable):
    var x: Int
    var b: Bool

    def get(ref self) -> ref[self.x] Int:
        return self.x

    def flag(ref self) -> ref[self.b] Bool:
        return self.b

    def spend(deinit self) -> Int:
        return self.x

    @staticmethod
    def mk(x: Int) -> Self:
        return Self(x, x > 2)


def take(x: Int, b: Bool = False) -> Int:
    return x + Int(b)


def takes(s: String) -> Int:
    return s.byte_length()


def owns(var s: String) -> Int:
    return s.byte_length()


def mk(x: Int) -> Box:
    return Box(x)


def idx(b: Box) -> Int:
    return 0


# by-value arguments reading a temporary's reference
def temp_ref(n: Int):
    print(take(Box(3).get(), Box(4).flag()))
    print(take(mk(n).get(), b=mk(n).me().flag()))
    print(take(Box(3).me().get()), takes(Box(12).name()), owns(Box(123).name()))
    print(take(Reg(3, True).get(), Reg.mk(3).flag()))


def temp_ref_order(n: Int):
    var k = n
    print(take(Box(k).get(), k > 1) + take(k, Box(k).flag()))


def temp_ref_print(n: Int):
    print(Box(3).get(), Box(4).flag(), Box(5).name(), mk(n).me())
    print(Reg(3, True).get(), Reg(3, True).flag())


# keyword subscripts reading a reference
def keyed(b: Box, c: Box):
    print(b[i=c.get()])
    print(b[i=mk(3).get()], b[i=take(c.get())])
    print(b[c.get(), t=c.name()], b[mk(1).get(), t=mk(2).name()])


# consuming a register temporary
def spends(n: Int):
    print(Reg(n, True).spend(), Reg.mk(n).spend())
    var r = Reg(n, False)
    print(r.spend())


def opt(n: Int):
    print(Optional(n).value(), Optional(True).value())
    print(Optional(n).or_else(3), Optional(String("s")).or_else("t"))


def main():
    temp_ref(2)
    temp_ref_order(2)
    temp_ref_print(2)
    var b = Box(1)
    var c = Box(2)
    keyed(b, c)
    spends(4)
    opt(5)
"#;

#[test]
fn emits_arguments_reading_a_temporary_reference() {
    emits(
        TEMPORARY_REFERENCES,
        &["temp_ref", "temp_ref_order", "temp_ref_print"],
    );
}

#[test]
fn emits_keyword_subscripts_reading_a_reference() {
    emits(TEMPORARY_REFERENCES, &["keyed"]);
}

/// A `deinit self` call over a temporary holding no loan takes the value,
/// through the slot its call's result has.
#[test]
fn emits_consumed_value_temporaries() {
    emits(TEMPORARY_REFERENCES, &["spends", "opt"]);
}

/// Calls returning a reference to a `Bool`, among others, as arguments and
/// as display elements.
const RETURNED_REFERENCES: &str = r#"
def first[*Ts: Writable](*args: *Ts) -> ref[args.origin] Ts[0]:
    return args[0]


def ident[T: AnyType](ref x: T) -> ref[x] T:
    return x


def plain(ref b: Bool) -> ref[b] Bool:
    return b


def pick(b: Bool) -> Bool:
    return b


def prints(b: Bool, s: String, i: Int):
    print(first(b), first(s), first(i), first(False), first("a"))
    print(ident(b), ident(s), ident(i))


def tuples():
    var t = (True, 1, String("s"), 2.5)
    print(t[0], t[1], t[2], t[3])
    var l = [True, False]
    print(l[0], l[1], not l[0])


def args(mut b: Bool):
    print(pick(plain(b)), plain(b), pick(first(b)), pick(ident(b)))


def lists(b: Bool, mut c: Bool):
    var l = [first(b), plain(c), ident(b)]
    print(l[0], len(l))


def main():
    prints(True, "x", 3)
    tuples()
    var b = True
    args(b)
    lists(True, b)
"#;

#[test]
fn emits_boolean_references() {
    emits(RETURNED_REFERENCES, &["prints", "tuples", "args", "lists"]);
}

/// Several calls returning a reference in one argument list, each starting
/// at its own call's setup when an earlier one's operand was taken back.
const DEFERRED_REFERENCES: &str = r#"
def first[*Ts: Writable](*args: *Ts) -> ref[args.origin] Ts[0]:
    return args[0]


def ident[T: AnyType](ref x: T) -> ref[x] T:
    return x


def two(a: Int, b: Int) -> Int:
    return a + b


def lit_then_lit():
    print(first(1), first(2))


def bool_then_bool():
    print(first(True), first(False))


def lit_then_name(b: Int):
    print(first(1), first(b))


def name_then_lit(b: Int):
    print(first(b), first(1))


def op_then_name(b: Int):
    print(first(b + 1), first(b))


def str_then_name(b: String):
    print(first("a"), first(b))


def value_args(b: Int):
    print(two(first(1), first(b)))


def ident_args(b: Int):
    print(ident(b), ident(b + 1), first(b + 2))


def fields_deferred(b: Holder):
    print(first(b.x), first(b.s), ident(b.s), first(1), first(b.x + 1))


def noisy(tag: Int) -> Int:
    print("noisy", tag)
    return tag


def loud[*Ts: Writable](*args: *Ts) -> ref[args.origin] Ts[0]:
    print("loud", args[0])
    return args[0]


def effects(b: Int):
    print(loud(b), loud(1), loud("a"), noisy(3), loud(noisy(4)), loud(b))
    print(two(loud(b), loud(1)), two(loud(noisy(5)), noisy(6)))


def main():
    lit_then_lit()
    bool_then_bool()
    lit_then_name(1)
    name_then_lit(1)
    op_then_name(1)
    str_then_name("s")
    value_args(2)
    var n = 3
    ident_args(n)
    fields_deferred(Holder())
    effects(7)


struct Holder(Copyable):
    var x: Int
    var s: String

    def __init__(out self):
        self.x = 4
        self.s = "h"
"#;

#[test]
fn emits_deferred_reference_calls_in_order() {
    emits(
        DEFERRED_REFERENCES,
        &[
            "lit_then_lit",
            "bool_then_bool",
            "lit_then_name",
            "name_then_lit",
            "op_then_name",
            "str_then_name",
            "value_args",
            "ident_args",
            "fields_deferred",
            "effects",
        ],
    );
}

/// Constants a type carries (its lane dtype, a parameter read off it) as
/// arguments of every convention.
const TYPE_CONSTANTS: &str = r"
struct S[o: Bool, n: Int](TrivialRegisterPassable):
    def __init__(out self):
        pass


def show(*xs: Bool):
    print(len(xs), xs[0])


def own(var *xs: Bool):
    print(len(xs))


def kw(d: DType, *, e: DType = DType.int8) -> Bool:
    return d == e


def gen[T: Writable](x: T):
    print(x)


def gens[T: Writable & Deinitable](var x: T):
    print(x)


def ref_[T: Writable](ref x: T):
    print(x)


def simd[d: DType](v: Scalar[d]):
    print(v.dtype, Scalar[d].dtype, SIMD[d, 4].dtype)


def main():
    show(S[True, 1].o, False)
    own(S[True, 1].o, S[False, 2].o)
    print(kw(Int8.dtype), kw(Int8.dtype, e=UInt8.dtype))
    gen(Int8.dtype)
    gens(Int8.dtype)
    gen(S[True, 7].o)
    gen(S[True, 7].n)
    print(S[True, 7].n, S[True, 7].o, S[True, 7].n + 1, not S[True, 7].o)
    simd(Int16(3))
    print(Int8.dtype == DType.int8, Float32.dtype)
    var t = (Int8.dtype, S[False, 1].o)
    print(t[0], t[1])
";

#[test]
fn emits_type_constants() {
    emits(TYPE_CONSTANTS, &["kw", "simd", "main"]);
    emits(
        "def main():\n    var x: Float64 = 1.5\n    print(x.dtype)\n",
        &["main"],
    );
}

/// Truthiness of a parameter constant built where it is read, which loads
/// the slot once.
const CONSTANT_CONDITIONS: &str = r#"
def truthy[o: Optional[Int]]() -> Int:
    if o:
        return 1
    return 2 if not o else 3


def twice[o: Optional[Int]]() -> Bool:
    var a = 0
    while o:
        a += 1
        if a > 2:
            break
    return not o or Bool(o)


def strs[s: String]() -> Bool:
    if s:
        return not s
    return True


def values[o: Optional[Int]]():
    print(o.value(), o.or_else(3), o)


def local():
    comptime o = Optional(3)
    if o:
        print(o.value())
    comptime s = String("ab")
    if not s:
        print("no")


def main():
    print(truthy[Optional(3)](), truthy[None](), twice[Optional(1)]())
    print(strs["a"]())
    values[Optional(4)]()
    local()
"#;

#[test]
fn emits_conditions_over_constants() {
    emits(
        CONSTANT_CONDITIONS,
        &["truthy", "twice", "strs", "values", "local"],
    );
}

/// A static method called through a value evaluates a call's result and no
/// constant.
const STATIC_THROUGH_VALUES: &str = r#"
struct W[k: Int](ImplicitlyCopyable):
    var s: String

    def __init__(out self):
        self.s = "w"

    @staticmethod
    def get() -> Int:
        return Self.k

    @staticmethod
    def add[n: Int](x: Int) -> Int:
        return Self.k + n + x


def make() -> W[3]:
    print("made")
    return W[3]()


def const_():
    comptime a = W[4]()
    print(a.get(), a.add[2](1))


def param[w: W[5]]():
    print(w.get(), w.add[1](1))


def name(w: W[6]):
    print(w.get())


def temp():
    print(W[7]().get(), make().get())


def main():
    const_()
    param[W[5]()]()
    name(W[6]())
    temp()
"#;

#[test]
fn emits_static_calls_through_values() {
    emits(STATIC_THROUGH_VALUES, &["const_", "param", "name", "temp"]);
}

/// A binding of a value a `__getitem__` returned owns it, and holds no loan
/// of the collection.
#[test]
fn emits_bindings_of_owned_subscripts() {
    emits(
        include_str!("../assets/ok/ref_binding_owned_subscript_result.mojo"),
        &["main"],
    );
    emits(
        include_str!("../assets/ok/ref_binding_owned_subscript_base_moved.mojo"),
        &["element", "keyword", "field", "main"],
    );
}

/// A `var self` call takes a temporary that carries a loan out of its slot.
#[test]
fn emits_consumed_view_temporaries() {
    emits(
        include_str!("../assets/ok/consuming_receiver_view_temporary.mojo"),
        &["written", "returned", "chained", "main"],
    );
}

/// Every function each unit of the `std` package lowers to emits.
#[test]
fn library_bodies_emit() {
    let package = mojito::package::bundled_std_package(false)
        .expect("the bundled library imports")
        .expect("the bundled library is packaged");
    // One row of each unit, by where the unit's record starts.
    let rows: BTreeMap<Option<usize>, usize> = (0..package.declarations.body_count())
        .map(|row| {
            let range = package.declarations.body_range(row);
            (range.map(|range| range.start), row)
        })
        .collect();
    let rows: Vec<usize> = rows.into_values().collect();
    let next = AtomicUsize::new(0);
    let wrong = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(&row) = rows.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(error) = emit_package_unit(&package.units, row) {
                        let name = package.declarations.body_name(row);
                        wrong
                            .lock()
                            .expect("no unit panics")
                            .push(format!("std unit of `{name}`: {error}"));
                    }
                }
            });
        }
    });
    let wrong = wrong.into_inner().expect("no unit panics");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The suites of a statement and the statements of each, in the order they are
/// entered.
type Suites = Vec<(Suite, Vec<CheckedStmtId>)>;

/// [`SUITES`], checked. Its compiler-made names count what the process has
/// synthesized, so only emissions of one check compare.
fn checked_suites() -> (Context, CheckedProgram) {
    Compiler::default()
        .check_source(SUITES, Path::new("emit.mojo"))
        .expect("the probe checks")
        .into_parts()
}

/// The signatures of `checked`, which imports the bundled library.
fn declared_signatures(ctx: &mut Context, checked: &CheckedProgram) -> Signatures {
    let package = mojito::package::bundled_std_package(false)
        .expect("the bundled library imports")
        .expect("the bundled library is packaged");
    declare_signatures(ctx, checked.declarations(), Some(&package.declarations))
        .expect("the signatures are declared")
}

/// The text of the module the bodies of `checked` come to, all opened before
/// `take` takes their steps.
fn emitted_by_steps(
    ctx: &mut Context,
    checked: &CheckedProgram,
    take: impl FnOnce(&mut Context, &ProgramEmitter<'_>, &mut [OpenUnit]),
) -> String {
    let signatures = declared_signatures(ctx, checked);
    let mut emitter = ProgramEmitter::new(ctx, signatures, &|_| None).expect("they import");
    let (bodies, mut units): (Vec<_>, Vec<_>) = (checked.lowering_units(ctx).into_iter())
        .filter(|unit| !matches!(unit, LoweringUnit::Constant { .. }))
        .filter_map(|unit| emitter.begin(ctx, checked.body(), unit))
        .unzip();
    take(ctx, &emitter, &mut units);
    for (body, unit) in bodies.iter().zip(units) {
        emitter.end(ctx, checked.body(), body, unit);
    }
    let mut initializer = ProgramEmitter::open_initializer(ctx);
    let statements = checked.module_initializer();
    emitter.declare_statements(ctx, checked.body(), &mut initializer, &statements);
    emitter.emit_initializer(ctx, checked.body(), &initializer, &statements);
    let emitted = (emitter.finish(ctx)).unwrap_or_else(|errors| panic!("{errors:?}"));
    canonical_text(ctx, emitted.module).expect("the module prints")
}

/// `found` is `expected`, which a failure shows the first line of that differs.
#[track_caller]
fn same_lines(found: &str, expected: &str) {
    for (at, (found, expected)) in found.lines().zip(expected.lines()).enumerate() {
        assert_eq!(found, expected, "line {at}");
    }
    assert_eq!(found.lines().count(), expected.lines().count());
}

/// Each compound statement `steps` open, and its suites.
fn suites_by_statement(steps: &[BodyStep]) -> HashMap<CheckedStmtId, Suites> {
    let mut found = HashMap::new();
    let mut open: Vec<(CheckedStmtId, Suites)> = Vec::new();
    for step in steps {
        if let (BodyStep::Statement(id) | BodyStep::Open(id), Some((_, suites))) =
            (step, open.last_mut())
        {
            suites.last_mut().expect("a suite is entered").1.push(*id);
        }
        match step {
            BodyStep::Open(id) => open.push((*id, Vec::new())),
            BodyStep::Enter(_, suite) => {
                let (_, suites) = open.last_mut().expect("its statement is open");
                suites.push((*suite, Vec::new()));
            }
            BodyStep::Close(_) => found.extend(open.pop()),
            BodyStep::Statement(_) | BodyStep::End => {}
        }
    }
    found
}

/// Make each part of `node` unreadable that comes after the first `taken` of its
/// `suites` are entered, the statements of the last among them, and count them.
fn hide_later_parts(node: &mut CheckedStmt, suites: &Suites, taken: usize) -> usize {
    struct Hidden<I>(I);
    impl<I: Iterator<Item = bool>> NodeMap for Hidden<I> {
        fn expression(&mut self, id: CheckedNodeId) -> CheckedNodeId {
            let read = self.0.next() == Some(true);
            if read { id } else { CheckedNodeId(u32::MAX) }
        }
        fn statement(&mut self, id: CheckedStmtId) -> CheckedStmtId {
            let read = self.0.next() == Some(true);
            if read { id } else { CheckedStmtId(u32::MAX) }
        }
    }
    let comptime = matches!(
        node.op,
        CheckedStmtOp::ComptimeIf { .. }
            | CheckedStmtOp::ComptimeFor { .. }
            | CheckedStmtOp::ComptimeMatch { .. }
    );
    let anchor = match &node.op {
        CheckedStmtOp::Match { anchor, .. } | CheckedStmtOp::ComptimeMatch { anchor, .. } => {
            *anchor
        }
        _ => None,
    };
    let mut clustered = HashSet::new();
    if let CheckedStmtOp::Match { emission, .. } = &node.op {
        clustered_cases(emission, &mut clustered);
    }
    let is_clustered =
        |suite: &Suite| matches!(suite, Suite::Case(case) if clustered.contains(case));
    // A part before a suite's statements is what governs the suite.
    let mut governed = suites.len();
    let mut read: Vec<bool> = (node.op.parts().iter().rev())
        .map(|part| {
            if let StmtPart::Statement { id, .. } = part
                && let Some(at) = suites.iter().position(|(_, body)| body.contains(id))
            {
                governed = at;
                return at + 1 < taken;
            }
            let exempt = match part {
                StmtPart::Expression(_) => comptime,
                StmtPart::Statement { id, .. } => anchor == Some(*id),
            };
            exempt
                || governed < taken
                || (suites.get(governed)).is_some_and(|(suite, _)| is_clustered(suite))
        })
        .collect();
    read.reverse();
    let hidden = read.iter().filter(|read| !**read).count();
    node.op = node.op.map_operands(&mut Hidden(read.into_iter()));
    if let CheckedStmtOp::Match { cases, .. } | CheckedStmtOp::ComptimeMatch { cases, .. } =
        &mut node.op
    {
        for (suite, _) in &suites[taken..] {
            if let Suite::Case(case) = suite
                && !is_clustered(suite)
            {
                cases[*case].commands.clear();
                cases[*case].reads.clear();
            }
        }
    }
    hidden
}

/// The cases whose tests stand for a cluster's or a group's of `emission`.
fn clustered_cases(emission: &MatchEmission, cases: &mut HashSet<usize>) {
    for arm in &emission.arms {
        if let EmittedArm::Cluster(cluster) = arm {
            cases.insert(cluster.tested.case);
            for group in &cluster.groups {
                cases.insert(group.test.case);
                clustered_cases(&group.residuals, cases);
            }
            if let Some(complement) = &cluster.complement {
                clustered_cases(complement, cases);
            }
        }
    }
}

/// Emit every function of the package unit placing the function at `row`,
/// which is among them.
fn emit_package_unit(package: &Package, row: usize) -> Result<(), String> {
    let mut ctx = Context::new();
    mojito::dialect::register(&mut ctx).expect("the dialects register");
    let unit = package.unit(&mut ctx, row)?;
    let lowering = unit
        .program
        .unit()
        .ok_or("the unit's nodes are not of its kind")?;
    let imported = unit.declarations.imported.clone();
    load_package(
        &mut ctx,
        STD_PACKAGE,
        imported.ok_or("the unit imports no package")?,
    )
    .map_err(|error| error.disp(&ctx).to_string())?;
    let types = KgenModule::of_package(&ctx, STD_PACKAGE)
        .map(TypeDeclInfo::new)
        .map_err(|error| error.disp(&ctx).to_string())?;
    let input = EmitInput {
        checked: unit.program.body(),
        declarations: &unit.declarations,
        types: &types,
        locate: &mojito::locations::package_locate,
    };
    let module = ModuleOp::new(&mut ctx, "emitted".try_into().expect("an identifier"));
    module.get_operation().deref_mut(&ctx).attributes.set(
        ATTR_KEY_DEPENDENCIES.clone(),
        LinkDependenciesAttr(vec![STD_PACKAGE.to_string()]),
    );
    for (name, body) in emit_unit(&mut ctx, &input, lowering) {
        let op = body.map_err(|error| format!("`{name}` is not emitted: {error}"))?;
        loads_only_what_it_uses(&ctx, op)?;
        op.insert_at_back(module.get_body(&ctx, 0), &ctx);
    }
    verify(&ctx, module)
}

/// Each value the ops of `kind` in `main` produce is located at the text it
/// came from and the slot it was read out of, as `values` spells them.
fn locates<O: Op>(source: &str, values: &[(&str, Option<u32>)]) {
    let ImportedSource { ctx, module, .. } = Compiler::default()
        .import_source(source, Path::new("emit.mojo"))
        .expect("the probe is emitted");
    let ops: Vec<Ptr<Operation>> = module.get_body(&ctx, 0).deref(&ctx).iter(&ctx).collect();
    let spans: Vec<RegSpan> = ops
        .into_iter()
        .flat_map(|function| ordered_ops(&ctx, function))
        .filter(|op| Operation::is_op::<O>(*op, &ctx))
        .map(|op| {
            let results = op.deref(&ctx).get_num_results();
            let (_, spans) = op_spans(&ctx, op.deref(&ctx).loc(), results)
                .unwrap_or_else(|error| panic!("no spans: {}", error.disp(&ctx)));
            spans[0].clone().expect("the value has a span")
        })
        .collect();
    let located: Vec<(&str, Option<u32>)> = spans
        .iter()
        .map(|(span, origin)| (&source[span.span.0..span.span.1], *origin))
        .collect();
    assert_eq!(located, values);
    assert!(
        spans
            .iter()
            .all(|(span, _)| span.source.as_deref() == Some("emit.mojo"))
    );
}

fn compile(source: &str) -> CompiledProgram {
    Compiler::default()
        .compile_source(source, Path::new("emit.mojo"))
        .expect("the probe compiles")
}

/// The members synthesized for the closure storages of `source`.
fn storage_members(source: &str) -> Vec<String> {
    let compiled = compile(source);
    emitted_names(&compiled)
        .into_iter()
        .filter(|name| {
            name.contains("$__storage.")
                && compiled
                    .declarations()
                    .function(name)
                    .is_some_and(FunctionDeclaration::is_synthesized)
        })
        .collect()
}

/// The names of the functions `compiled` emitted, in its module's order: the
/// check of lifetimes adds and removes none.
fn emitted_names(compiled: &CompiledProgram) -> Vec<String> {
    let (ctx, module) = compiled
        .module_at(ModuleStage::Lifetimes)
        .expect("the module is not taken");
    module_ops::names(&ctx, module)
}

/// `source` emits each of `bodies`, none loading a value nothing uses
/// ([`reads_for_nothing`]), and its module verifies and passes the check of
/// lifetimes, as a compile runs it on the module the emitter built.
fn emits(source: &str, bodies: &[&str]) {
    let ImportedSource {
        mut ctx, module, ..
    } = Compiler::default()
        .import_source(source, Path::new("emit.mojo"))
        .expect("the probe is emitted");
    for body in bodies {
        let op = module_ops::function(&ctx, module, body);
        loads_only_what_it_uses(&ctx, op).unwrap_or_else(|error| panic!("`{body}`: {error}"));
    }
    verify(&ctx, module).unwrap_or_else(|error| panic!("{error}"));
    let findings = check_lit_pipeline(&mut ctx, module)
        .unwrap_or_else(|error| panic!("{}", error.disp(&ctx)))
        .expect("the probe's ownership checks");
    assert_eq!(findings, Vec::<String>::new());
}

/// Verify `module` and, over it, the parameters its bodies name and the
/// symbols they call.
fn verify(ctx: &Context, module: ModuleOp) -> Result<(), String> {
    verify_operation(module.get_operation(), ctx)
        .and_then(|()| verify_parameters(ctx, module))
        .map_err(|error| format!("does not verify: {}", error.disp(ctx)))
}

/// Refuse a load in the generator `op` of a value nothing uses
/// ([`reads_for_nothing`]).
fn loads_only_what_it_uses(ctx: &Context, op: Ptr<Operation>) -> Result<(), String> {
    ordered_ops(ctx, op)
        .into_iter()
        .find(|inner| reads_for_nothing(ctx, *inner))
        .map_or(Ok(()), |load| {
            Err(format!("loads a value nothing uses: {}", load.disp(ctx)))
        })
}

/// Whether `op` loads a value nothing uses, where upstream's emitter loads an
/// lvalue only for a consumer of its value. A load through a converted pointer
/// is a `pop.load` the source spells.
fn reads_for_nothing(ctx: &Context, op: Ptr<Operation>) -> bool {
    let spelled = || {
        op.deref(ctx)
            .get_operand(0)
            .defining_op()
            .is_some_and(|address| Operation::is_op::<PointerConvertOp>(address, ctx))
    };
    Operation::is_op::<RefLoadOp>(op, ctx)
        && !op.deref(ctx).get_result(0).is_used(ctx)
        && !spelled()
}
