# RUN: mojito import-mojo %s | FileCheck %s

# Expressions flatten to values in evaluation order, each binding one store. A
# call takes a memory-only operand by the address of where it lies, and a
# register-passable one by value.

from std.ffi import c_size_t, external_call


# The sum is one call of `IntLiteral`'s `__add__` over the two constants, one
# store binds it, and the return reads the slot stored.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "arithmetic"
# CHECK: [[X:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"x"
# CHECK-NEXT: [[ONE:[a-z0-9_]+]] = kgen.param_constant {{.*}}pop.int_literal <1>
# CHECK-NEXT: [[TWO:[a-z0-9_]+]] = kgen.param_constant {{.*}}pop.int_literal <2>
# CHECK-NEXT: [[SUM:[a-z0-9_]+]] = kgen.call ([[ONE]], [[TWO]]) [] [callee: kgen.func_symbol <"IntLiteral.__add__
# CHECK-NEXT: [[LANE:[a-z0-9_]+]] = mojito.literal_materialize ([[SUM]])
# CHECK-NEXT: [[INT:[a-z0-9_]+]] = kgen.struct_create ([[LANE]])
# CHECK-NEXT: lit.ref_store ([[INT]], [[X]])
# CHECK-NEXT: [[READ:[a-z0-9_]+]] = lit.ref_load ([[X]])
# CHECK-NEXT: hlcf.return [[READ]]
def arithmetic() -> Int:
    var x: Int = 1 + 2
    return x


def g(x: Int) -> Int:
    return x


def f(x: Int):
    pass


# `f(g(x))` reads `x`, calls `g` on it, and calls `f` on `g`'s result, with
# nothing between them.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "nested_calls"
# CHECK: [[X:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"x"
# CHECK: [[READ:[a-z0-9_]+]] = lit.ref_load ([[X]])
# CHECK-NEXT: [[INNER:[a-z0-9_]+]] = kgen.call ([[READ]]) [] [callee: kgen.func_symbol <"g"
# CHECK-NEXT: kgen.call ([[INNER]]) [] [callee: kgen.func_symbol <"f"
# CHECK-NEXT: hlcf.return
def nested_calls():
    var x = 1
    f(g(x))


# `t = s^` moves out of the variable. (An owned parameter takes the slot's
# storage instead, as a forward: `decls/slots.mojo`.)
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "transfer"
# CHECK: [[S:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"s"
# CHECK: [[T:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"t"
# CHECK: [[MOVED:[a-z0-9_]+]] = lit.load_consume ([[S]]) {{.*}}var_use <Move,
# CHECK-NEXT: lit.ref_store ([[MOVED]], [[T]])
def transfer():
    var s = String("a")
    var t = s^
    print(t)


@fieldwise_init
struct Pair(Copyable, Movable):
    var key: String
    var value: Int


def make_pair() -> Pair:
    return Pair("a", 2)


# A read of a field names the field's place, here by the address `print` takes
# it by, so which field is read stays known. It is not a field of the loaded
# struct.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "member_read"
# CHECK: [[P:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"p"
# CHECK-NOT: mojito.field_get
# CHECK-NOT: lit.ref_load ([[P]])
# CHECK: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[P]]) [] [field: builtin.string "value"]
# CHECK-NEXT: [[ADDRESS:[a-z0-9_]+]] = mojito.ref_make ([[FIELD]])
# CHECK-NOT: mojito.field_get
# CHECK-NOT: lit.ref_load ([[P]])
# CHECK: lit.ref_pack_create ([[ADDRESS]])
# CHECK-NOT: mojito.field_get
# CHECK-NOT: lit.ref_load ([[P]])
def member_read():
    var p = make_pair()
    print(p.value)


# `p.key^` moves out of that field's place alone, not out of `p`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "partial_move"
# CHECK: [[P:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"p"
# CHECK: [[X:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"x"
# CHECK-NOT: lit.load_consume ([[P]])
# CHECK: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[P]]) [] [field: builtin.string "key"]
# CHECK-NEXT: [[MOVED:[a-z0-9_]+]] = lit.load_consume ([[FIELD]])
# CHECK-NEXT: lit.ref_store ([[MOVED]], [[X]])
# CHECK-NOT: lit.load_consume ([[P]])
def partial_move():
    var p = make_pair()
    var x = p.key^
    p.key = String("b")
    print(x, p.key)


@no_inline
def show(s: String) -> Int:
    return s.byte_length()


@no_inline
def bump(x: Int) -> Int:
    return x + 1


@no_inline
def make() -> String:
    return String("abc")


# A memory-only temporary lives in its call-result slot, and a `read` parameter
# takes that slot's address, as upstream's `lit.call` takes a `!lit.ref` of the
# rvalue it materialized. An `Int` stays a value.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "temporaries"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"__module$std$string$String"
# CHECK: [[STRING:[a-z0-9_]+]] = kgen.call () [] [callee: kgen.func_symbol <"make"
# CHECK-NEXT: lit.ref_store ([[STRING]], [[TMP]])
# CHECK-NEXT: [[ADDRESS:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: {{.*}} = kgen.call ([[ADDRESS]]) [] [callee: kgen.func_symbol <"show"
# CHECK: [[THREE:[a-z0-9_]+]] = kgen.param_constant {{.*}}kgen.simd <3 : {{.*}}kgen.dtype_constant <int>
# CHECK-NEXT: {{.*}} = kgen.call ([[THREE]]) [] [callee: kgen.func_symbol <"bump"
def temporaries():
    print(show(make()))
    print(bump(Int(3)))


# A call through a `def(...)` bound takes the callee's reference first, before
# its arguments are evaluated. A field and a reference parameter are addressed
# where they lie, and nothing loads the callable.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "H.go"
# CHECK: ^{{.*}}([[SELF:[a-z0-9_]+]]: lit.ref <
# CHECK-NEXT: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SELF]]) [] [field: builtin.string "f"]
# CHECK-NEXT: [[CALLEE:[a-z0-9_]+]] = mojito.ref_make ([[FIELD]])
# CHECK-NOT: lit.ref_load
# CHECK-NOT: mojito.field_get
# CHECK: mojito.call_method ([[CALLEE]], {{.*}}) [] [mojito_method_call: mojito.method_call <"__call__"
# CHECK-NEXT: hlcf.return
struct H[F: def(Int) -> Int](Movable):
    var f: Self.F

    def __init__(out self, var f: Self.F):
        self.f = f^

    def go(self) -> Int:
        return self.f(3)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "by_mut"
# CHECK: ^{{.*}}([[F:[a-z0-9_]+]]: lit.ref <
# CHECK-NEXT: [[CALLEE:[a-z0-9_]+]] = mojito.ref_make ([[F]])
# CHECK-NOT: lit.ref_load
# CHECK-NOT: mojito.field_get
# CHECK: mojito.call_method ([[CALLEE]], {{.*}}) [] [mojito_method_call: mojito.method_call <"__call__"
# CHECK-NEXT: hlcf.return
def by_mut[F: def(Int) -> Int](mut f: F) -> Int:
    return f(3)


def dbl(x: Int) -> Int:
    return x * 2


@no_inline
def apply[F: def(Int) -> Int](f: F) -> Int:
    return f(3)


@no_inline
def apply_val(f: def(x: Int) thin -> Int) -> Int:
    return f(3)


# A `def(...)` bound does not refine `RegisterPassable`, so a function name or
# a nested `def` passed there is stored in a hidden slot, whose type names the
# function, and passed by that slot's address. A `thin` function type is
# register-passable, and its value is passed.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "function_values"
# CHECK: [[DBL:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$mat_{{.*}}lit.struct <"$inflated${{.*}}kgen.func_symbol <"dbl", []>
# CHECK: [[TPL:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$mat_{{.*}}lit.struct <"$inflated${{.*}}kgen.func_symbol <"function_values$tpl$ov$Int", []>
# CHECK: [[ADDRESS:[a-z0-9_]+]] = mojito.ref_make ([[DBL]])
# CHECK-NEXT: {{.*}} = kgen.call ([[ADDRESS]]) [] [callee: kgen.func_symbol <"apply", [Ty(lit.struct <"$inflated${{.*}}func_symbol <"dbl"
# CHECK: [[ADDRESS:[a-z0-9_]+]] = mojito.ref_make ([[TPL]])
# CHECK-NEXT: {{.*}} = kgen.call ([[ADDRESS]]) [] [callee: kgen.func_symbol <"apply", [Ty(lit.struct <"$inflated${{.*}}func_symbol <"function_values$tpl$ov$Int"
# CHECK: [[VALUE:[a-z0-9_]+]] = kgen.param_constant {{.*}}kgen.func_symbol <"dbl", []>
# CHECK-NEXT: {{.*}} = kgen.call ([[VALUE]]) [] [callee: kgen.func_symbol <"apply_val"
def function_values():
    print(apply(dbl))

    def tpl(x: Int) -> Int:
        return x * 3

    print(apply(tpl))
    print(apply_val(dbl))


# A parameter's value at a by-address `read` parameter is a temporary too. The
# call reads its slot, and does not take it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "parameter_value"
# CHECK: [[DTYPE:[a-z0-9_]+]] = kgen.param_constant {{.*}}kgen.param_decl_ref <"parameter_value", 0, "dtype">
# CHECK-NEXT: lit.ref_store ([[DTYPE]], [[TMP:[a-z0-9_]+]])
# CHECK-NEXT: [[CONTAINER:[a-z0-9_]+]] = lit.ref_load (
# CHECK-NEXT: [[ADDRESS:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NOT: lit.load_consume ([[TMP]])
# CHECK: kgen.call ([[CONTAINER]], [[ADDRESS]]) [] [callee: kgen.func_symbol <"Tuple.__contains__"
# CHECK-NOT: lit.load_consume ([[TMP]])
def parameter_value[dtype: DType]() -> Bool:
    return dtype in (DType.float32, DType.float64)


struct C(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __iadd__(mut self, rhs: Self):
        self.v += rhs.v


struct Total(Copyable):
    var v: Int

    @implicit
    def __init__(out self, c: C):
        self.v = c.v


struct Converting(Movable):
    var first: C
    var last: Int

    def __init__(out self, var first: C):
        self.first = first^
        self.last = 0

    def __getitem__(self, i: Int) -> C:
        return self.first.copy()

    def __setitem__(mut self, i: Int, value: Total):
        self.last = value.v


struct Owned(Movable):
    var first: C

    def __init__(out self, var first: C):
        self.first = first^

    def __getitem__(self, i: Int) -> C:
        return self.first.copy()

    def __setitem__(mut self, i: Int, var value: C):
        self.first = value^


# `c[0] += x` stores the getter's result, adds to it, and passes it to the
# setter. A setter whose `value: Total` converts it reads its slot by address,
# for the caller to destroy, as upstream's caller destroys the getter's
# `__call_result_tmp__`, and takes the conversion's slot by address. A `var
# value` takes the result out of its slot.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "augmented_setters"
# CHECK: [[ADDEND:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"C"
# CHECK: [[GOT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"C"
# CHECK: [[CONVERTED:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"Total"
# CHECK: [[ADDEND:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"C"
# CHECK: [[OWNED:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"C"
# CHECK-NOT: lit.load_consume ([[GOT]])
# CHECK: [[RESULT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Converting.__getitem__"
# CHECK-NEXT: lit.ref_store ([[RESULT]], [[GOT]])
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"C.__iadd__"
# CHECK-NOT: lit.load_consume ([[GOT]])
# CHECK: [[SOURCE:[a-z0-9_]+]] = mojito.ref_make ([[GOT]])
# CHECK-NEXT: [[TOTAL:[a-z0-9_]+]] = kgen.call ([[SOURCE]]) [] [callee: kgen.func_symbol <"Total.__init__"
# CHECK-NEXT: lit.ref_store ([[TOTAL]], [[CONVERTED]])
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = mojito.ref_make ([[CONVERTED]])
# CHECK-NOT: lit.load_consume ([[GOT]])
# CHECK: kgen.call ({{.*}}, [[VALUE]]) [] [callee: kgen.func_symbol <"Converting.__setitem__"
# CHECK-NOT: lit.load_consume ([[GOT]])
# CHECK: [[RESULT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Owned.__getitem__"
# CHECK-NEXT: lit.ref_store ([[RESULT]], [[OWNED]])
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"C.__iadd__"
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.load_consume ([[OWNED]]) {{.*}}var_use <Forward,
# CHECK: kgen.call ({{.*}}, [[VALUE]]) [] [callee: kgen.func_symbol <"Owned.__setitem__"
# CHECK-NOT: lit.load_consume ([[GOT]])
def augmented_setters(mut c: Converting, mut o: Owned):
    c[0] += C(4)
    o[0] += C(2)


struct W(Copyable, Movable):
    var x: Int

    @implicit
    def __init__(out self, x: Int):
        self.x = x


struct R(ImplicitlyCopyable, TrivialRegisterPassable):
    var x: Int

    @implicit
    def __init__(out self, x: Int):
        self.x = x


struct Memory:
    var n: Int

    def __getitem__(self, i: Int) -> W:
        return W(self.n)

    def __setitem__(mut self, i: Int, value: W):
        self.n = value.x


struct Register:
    var n: Int

    def __getitem__(self, i: Int) -> R:
        return R(self.n)

    def __setitem__(mut self, i: Int, value: R):
        self.n = value.x


# `m[0] = k` converts `k` to the setter's memory-only `W` in a call-result slot
# and passes that slot's address, as upstream's `SubscriptDLValue` store does.
# `R` is register-passable, and stays a value.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "converted_stores"
# CHECK: ^{{.*}}, [[K:[a-z0-9_]+]]: lit.ref <
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"W"
# CHECK-NOT: lit.load_consume ([[TMP]])
# CHECK: [[INT:[a-z0-9_]+]] = lit.ref_load ([[K]])
# CHECK-NEXT: [[RESULT:[a-z0-9_]+]] = kgen.call ([[INT]]) [] [callee: kgen.func_symbol <"W.__init__"
# CHECK-NEXT: lit.ref_store ([[RESULT]], [[TMP]])
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NOT: lit.load_consume ([[TMP]])
# CHECK: kgen.call ({{.*}}, [[VALUE]]) [] [callee: kgen.func_symbol <"Memory.__setitem__"
# CHECK-NOT: lit.load_consume ([[TMP]])
# CHECK: [[INT:[a-z0-9_]+]] = lit.ref_load ([[K]])
# CHECK-NEXT: [[RESULT:[a-z0-9_]+]] = kgen.call ([[INT]]) [] [callee: kgen.func_symbol <"R.__init__"
# CHECK: kgen.call ({{.*}}, [[RESULT]]) [] [callee: kgen.func_symbol <"Register.__setitem__"
def converted_stores(mut m: Memory, mut r: Register, k: Int):
    m[0] = k
    r[0] = k


struct Pointers[o: Origin[mut=False]]:
    var src: Pointer[List[String], Self.o]
    var data: Pointer[String, MutUntrackedOrigin]
    var ints: Pointer[Int, MutUntrackedOrigin]


@no_inline
def total(l: List[String]) -> Int:
    return len(l)


# A pointer's pointee at a by-address `read` passes the reference the pointer's
# `__getitem__` returns, held in a slot of its own, as upstream's `lit.call`
# takes the `!lit.ref` the getter yields. An `Int` pointee is copied out.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "pointees"
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.__getitem__$ov$
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[SLOT:[a-z0-9_]+]]) {{.*}}: <(lit.ref <{{.*}}, lit.ref <lit.ref <
# CHECK: [[ADDRESS:[a-z0-9_]+]] = mojito.ref_make ([[SLOT]])
# CHECK-NEXT: {{.*}} = kgen.call ([[ADDRESS]]) [] [callee: kgen.func_symbol <"total"
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.__getitem__$ov$
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[SLOT:[a-z0-9_]+]]) {{.*}}: <(lit.ref <{{.*}}, lit.ref <lit.ref <
# CHECK: [[ADDRESS:[a-z0-9_]+]] = mojito.ref_make ([[SLOT]])
# CHECK-NEXT: {{.*}} = kgen.call ([[ADDRESS]]) [] [callee: kgen.func_symbol <"show"
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.__getitem__$ov$
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[SLOT:[a-z0-9_]+]])
# CHECK: [[LOADED:[a-z0-9_]+]] = lit.ref_load ([[SLOT]])
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = mojito.value_copy ([[LOADED]])
# CHECK-NEXT: {{.*}} = kgen.call ([[VALUE]]) [] [callee: kgen.func_symbol <"bump"
def pointees(h: Pointers) -> Int:
    return total(h.src[]) + show(h.data[0]) + bump(h.ints[0])


struct Loud(ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy", copy.v)


# A copy of a pointer's subscript reads through the reference the declared
# `Pointer.__getitem__` returns, over an unsafe pointer (`p[0]`), one with an
# origin (`p[]`), and a local `Pointer(to=a)`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copied_element"
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.__getitem__$ov$
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[SLOT:[a-z0-9_]+]])
# CHECK: [[LOADED:[a-z0-9_]+]] = lit.ref_load ([[SLOT]]) {{.*}}: <(lit.ref <lit.ref <lit.struct <"Loud"
# CHECK-NEXT: [[COPY:[a-z0-9_]+]] = mojito.value_copy ([[LOADED]]) [] [mojito_constructor: kgen.func_symbol <"Loud.__copyinit__"
# CHECK-NEXT: hlcf.return [[COPY]]
def copied_element(p: Pointer[Loud, _]) -> Loud:
    return p[0]


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copied_pointee"
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.__getitem__$ov$
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[SLOT:[a-z0-9_]+]])
# CHECK: [[LOADED:[a-z0-9_]+]] = lit.ref_load ([[SLOT]]) {{.*}}: <(lit.ref <lit.ref <lit.struct <"Loud"
# CHECK-NEXT: [[COPY:[a-z0-9_]+]] = mojito.value_copy ([[LOADED]]) [] [mojito_constructor: kgen.func_symbol <"Loud.__copyinit__"
# CHECK-NEXT: hlcf.return [[COPY]]
def copied_pointee[o: ImmOrigin](p: Pointer[Loud, o]) -> Loud:
    return p[]


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "copied_local_pointee"
# CHECK: [[Z:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"z"
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.__getitem__$ov$
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[SLOT:[a-z0-9_]+]])
# CHECK: [[LOADED:[a-z0-9_]+]] = lit.ref_load ([[SLOT]]) {{.*}}: <(lit.ref <lit.ref <lit.struct <"Loud"
# CHECK-NEXT: [[COPY:[a-z0-9_]+]] = mojito.value_copy ([[LOADED]]) [] [mojito_constructor: kgen.func_symbol <"Loud.__copyinit__"
# CHECK-NEXT: lit.ref_store ([[COPY]], [[Z]])
def copied_local_pointee() -> Int:
    var a = Loud(1)
    var pa = Pointer(to=a)
    var z = pa[]
    return z.v


@fieldwise_init
struct Holder(Copyable, Movable):
    var pair: Pair


def first(ref h: Holder) -> ref[h.pair] Pair:
    return h.pair


# A copied field of a returned reference, or of a subscript's, is a projection
# of that reference, as upstream's `!lit.ref` field is: the copy reads the
# field's place, never a field of the loaded referent.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "field_of_a_result"
# CHECK: [[K:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"k"
# CHECK-NOT: mojito.field_get
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"first"
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[SLOT:[a-z0-9_]+]])
# CHECK-NOT: mojito.field_get
# CHECK: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SLOT]]) [] [field: builtin.string "key"]
# CHECK-NEXT: [[LOADED:[a-z0-9_]+]] = lit.ref_load ([[FIELD]])
# CHECK-NEXT: [[COPY:[a-z0-9_]+]] = mojito.value_copy ([[LOADED]])
# CHECK-NEXT: lit.ref_store ([[COPY]], [[K]])
# CHECK-NOT: mojito.field_get
def field_of_a_result(h: Holder) -> String:
    var k = first(h).key
    return k


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "field_of_an_element"
# CHECK: [[K:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"k"
# CHECK-NOT: mojito.field_get
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"List.__getitem__
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[SLOT:[a-z0-9_]+]])
# CHECK-NOT: mojito.field_get
# CHECK: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[SLOT]]) [] [field: builtin.string "key"]
# CHECK-NEXT: [[LOADED:[a-z0-9_]+]] = lit.ref_load ([[FIELD]])
# CHECK-NEXT: [[COPY:[a-z0-9_]+]] = mojito.value_copy ([[LOADED]])
# CHECK-NEXT: lit.ref_store ([[COPY]], [[K]])
# CHECK-NOT: mojito.field_get
def field_of_an_element(xs: List[Pair]) -> String:
    var k = xs[0].key
    return k


# A `ref` getter's result at a by-address pack element (`text.write(xs[0])`)
# passes the returned reference, whatever the referent. At a by-value `Int` it
# is copied out.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "elements"
# CHECK: [[TEXT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"text"
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"List.__getitem__
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[SLOT:[a-z0-9_]+]])
# CHECK: [[ADDRESS:[a-z0-9_]+]] = mojito.ref_make ([[SLOT]]) {{.*}}-> (lit.ref <lit.struct <"SIMD"
# CHECK: kgen.call ({{[a-z0-9_]+}}, [[ADDRESS]]) [] [callee: kgen.func_symbol <"__module$std$string$String.write$
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"List.__getitem__
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[SLOT:[a-z0-9_]+]])
# CHECK: [[LOADED:[a-z0-9_]+]] = lit.ref_load ([[SLOT]])
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = mojito.value_copy ([[LOADED]])
# CHECK-NEXT: {{.*}} = kgen.call ([[VALUE]]) [] [callee: kgen.func_symbol <"bump"
def elements(digits: List[Int]):
    var text = String()
    text.write(digits[0])
    print(text, bump(digits[1]))


@fieldwise_init
struct Trivial(TrivialRegisterPassable):
    var x: Int


def read_memory(a: Pair, b: Pair) -> Int:
    return a.value + b.value


def read_trivial(a: Trivial, b: Trivial) -> Int:
    return a.x + b.x


# A `read` parameter of a memory-only type takes the address of each argument,
# the same place twice included. One of a register-passable type takes a value.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "read_arguments"
# CHECK: ^{{.*}}([[P:[a-z0-9_]+]]: lit.ref <lit.struct <"Pair"{{.*}}, [[T:[a-z0-9_]+]]: lit.ref <lit.struct <"Trivial"
# CHECK-NEXT: [[FIRST:[a-z0-9_]+]] = mojito.ref_make ([[P]])
# CHECK-NEXT: [[SECOND:[a-z0-9_]+]] = mojito.ref_make ([[P]])
# CHECK-NEXT: {{.*}} = kgen.call ([[FIRST]], [[SECOND]]) [] [callee: kgen.func_symbol <"read_memory"
# CHECK-NEXT: [[FIRST:[a-z0-9_]+]] = lit.ref_load ([[T]])
# CHECK-NEXT: [[SECOND:[a-z0-9_]+]] = lit.ref_load ([[T]])
# CHECK-NEXT: {{.*}} = kgen.call ([[FIRST]], [[SECOND]]) [] [callee: kgen.func_symbol <"read_trivial"
def read_arguments(p: Pair, t: Trivial) -> Int:
    return read_memory(p, p) + read_trivial(t, t)


# A call through a function value or a `def(...)` bound reads its operands'
# conventions off the function type, a `read` or a `mut` of a memory-only type
# by address, an `Int` by value. A function value is register-passable, and
# loaded. A `def(...)` bound does not refine `RegisterPassable`, so its callee
# is a reference.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "through_a_value"
# CHECK: ^{{.*}}([[F:[a-z0-9_]+]]: lit.ref <kgen.func <{{.*}}, [[P:[a-z0-9_]+]]: lit.ref <lit.struct <"Pair"{{.*}}, [[N:[a-z0-9_]+]]: lit.ref <lit.struct <"SIMD"
# CHECK-NEXT: [[CALLEE:[a-z0-9_]+]] = lit.ref_load ([[F]])
# CHECK-NEXT: [[PAIR:[a-z0-9_]+]] = mojito.ref_make ([[P]])
# CHECK-NEXT: [[INT:[a-z0-9_]+]] = lit.ref_load ([[N]])
# CHECK-NEXT: {{.*}} = kgen.call_indirect ([[CALLEE]], [[PAIR]], [[INT]])
def through_a_value(f: def(Pair, Int) thin -> Int, p: Pair, n: Int) -> Int:
    return f(p, n)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "through_a_mut_value"
# CHECK: ^{{.*}}([[F:[a-z0-9_]+]]: lit.ref <kgen.func <{{.*}}, [[P:[a-z0-9_]+]]: lit.ref <lit.struct <"Pair"
# CHECK-NEXT: [[CALLEE:[a-z0-9_]+]] = lit.ref_load ([[F]])
# CHECK-NEXT: [[PAIR:[a-z0-9_]+]] = mojito.ref_make ([[P]])
# CHECK: kgen.call_indirect ([[CALLEE]], [[PAIR]])
def through_a_mut_value(f: def(mut Pair) thin -> Int, mut p: Pair) -> Int:
    return f(p)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "through_a_bound"
# CHECK: ^{{.*}}([[F:[a-z0-9_]+]]: lit.ref <kgen.param <{{.*}}, [[P:[a-z0-9_]+]]: lit.ref <lit.struct <"Pair"
# CHECK-NEXT: [[CALLEE:[a-z0-9_]+]] = mojito.ref_make ([[F]])
# CHECK-NEXT: [[PAIR:[a-z0-9_]+]] = mojito.ref_make ([[P]])
# CHECK-NEXT: {{.*}} = mojito.call_method ([[CALLEE]], [[PAIR]]) [] [mojito_method_call: mojito.method_call <"__call__"
def through_a_bound[F: def(Pair) -> Int](f: F, p: Pair) -> Int:
    return f(p)


struct Counted(Copyable, RegisterPassable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v + 1


# A register-passable operand is a value, which names no storage: the receiver
# of each `Pointer` method, the source of a copy, and the receiver of `SIMD`'s
# getter. So is the updated element its setter takes.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "register_passable_operands"
# CHECK: ^{{.*}}([[P:[a-z0-9_]+]]: lit.ref <lit.struct <"Pointer"{{.*}}, [[C:[a-z0-9_]+]]: lit.ref <lit.struct <"Counted"
# CHECK: [[V:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"v"
# CHECK-NOT: mojito.ref_make ([[P]])
# CHECK: [[POINTER:[a-z0-9_]+]] = lit.ref_load ([[P]])
# CHECK: kgen.call ([[POINTER]], {{.*}}) [] [callee: kgen.func_symbol <"Pointer.__getitem__$ov$
# CHECK-NOT: mojito.ref_make ([[P]])
# CHECK: [[POINTER:[a-z0-9_]+]] = lit.ref_load ([[P]])
# CHECK-NEXT: {{.*}} = kgen.call ([[POINTER]]) [] [callee: kgen.func_symbol <"Pointer.__int__"
# CHECK-NOT: mojito.ref_make ([[P]])
# CHECK: [[POINTER:[a-z0-9_]+]] = lit.ref_load ([[P]])
# CHECK-NEXT: {{.*}} = kgen.call ([[POINTER]]) [] [callee: kgen.func_symbol <"Pointer.unsafe_free"
# CHECK-NOT: mojito.ref_make ([[P]])
# CHECK-NOT: mojito.ref_make ([[C]])
# CHECK: [[SOURCE:[a-z0-9_]+]] = lit.ref_load ([[C]])
# CHECK-NEXT: {{.*}} = kgen.call ([[SOURCE]]) [] [callee: kgen.func_symbol <"Counted.__copyinit__"
# CHECK-NOT: mojito.ref_make ([[C]])
# CHECK: [[VECTOR:[a-z0-9_]+]] = lit.ref_load ([[V]])
# CHECK: [[ELEMENT:[a-z0-9_]+]] = kgen.call ([[VECTOR]], {{.*}}) [] [callee: kgen.func_symbol <"SIMD.__getitem__"
# CHECK-NEXT: lit.ref_store ([[ELEMENT]], [[TMP:[a-z0-9_]+]])
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"SIMD.__iadd__"
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[V]])
# CHECK: [[UPDATED:[a-z0-9_]+]] = lit.ref_load ([[TMP]])
# CHECK: kgen.call ([[RECEIVER]], {{[^,]*}}, [[UPDATED]]) [] [callee: kgen.func_symbol <"SIMD.__setitem__"
# CHECK: [[VECTOR:[a-z0-9_]+]] = lit.ref_load ([[V]])
# CHECK: kgen.call ([[VECTOR]], {{.*}}) [] [callee: kgen.func_symbol <"SIMD.__getitem__"
def register_passable_operands(
    p: Pointer[Int, MutUntrackedOrigin], c: Counted
):
    var v = SIMD[DType.int32, 4](1, 2, 3, 4)
    p[0] = 1
    print(p.__int__() != 0)
    p.unsafe_free()
    var d = Counted(copy=c)
    v[2] += 5
    print(d.v, v[2])


# `#pop.int_literal_convert<v> : T._mlir_type` is an attribute of the
# `!kgen.simd` it names, and so is the slot that holds it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "converted_literal"
# CHECK: [[S:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"s", false>]: <() -> (lit.ref <kgen.simd <Known(1), Known(int32)>,
# CHECK: [[FIVE:[a-z0-9_]+]] = kgen.param_constant {{.*}}kgen.simd <5 : {{.*}}Known(int32)
# CHECK-NEXT: lit.ref_store ([[FIVE]], [[S]])
def converted_literal() -> Int32:
    var s = __mlir_attr[
        `#pop.int_literal_convert<`, (5).value, `> : `, Int32._mlir_type
    ]
    return Int32(mlir_value=s)


struct Dropped(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __del__(deinit self):
        print("del", self.v)


# A store through a pointer writes the place its `__getitem__` gives, held
# before the value is evaluated, where `check-lifetimes` destroys what the store
# replaces.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "stores_through_pointers"
# CHECK-NOT: mojito.pointer_destroy
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.__getitem__$ov$
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[HANDLE:[a-z0-9_]+]])
# CHECK-NOT: mojito.pointer_destroy
# CHECK: [[VALUE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Dropped.__init__"
# CHECK-NEXT: lit.ref_store ([[VALUE]], [[HANDLE]])
# CHECK-NEXT: mojito.interiors_invalidate (
# CHECK-NOT: mojito.pointer_destroy
# CHECK: [[REFERENCE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Pointer.__getitem__$ov$
# CHECK-NEXT: lit.ref_store ([[REFERENCE]], [[HANDLE:[a-z0-9_]+]])
# CHECK-NOT: mojito.pointer_destroy
# CHECK: lit.ref_store ({{[a-z0-9_]+}}, [[HANDLE]])
# CHECK-NOT: mojito.pointer_destroy
def stores_through_pointers():
    var b = Dropped(1)
    var q = Pointer(to=b)
    q = Pointer(to=b)
    q[] = Dropped(2)
    var n = 1
    var m = Pointer(to=n)
    m = Pointer(to=n)
    m[] = 2
    print(b.v, n)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "show_all"
def show_all[*Ts: Writable](*args: *Ts) -> Int:
    return args.__len__()


# A pack is register-passable, and spread by value.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "spread_pack"
# CHECK: ^{{.*}}([[ARGS:[a-z0-9_]+]]: lit.ref <
# CHECK-NEXT: [[PACK:[a-z0-9_]+]] = lit.ref_load ([[ARGS]])
# CHECK-NEXT: {{.*}} = kgen.call ([[PACK]]) [] [callee: kgen.func_symbol <"show_all"
def spread_pack[*Ts: Writable](*args: *Ts) -> Int:
    return show_all(*args)


# Beside other operands it is concatenated to a pack of them. A `read`
# parameter among those lies in a slot of the call's own, not at its address.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "concatenated_pack"
# CHECK: ^{{.*}}([[N:[a-z0-9_]+]]: lit.ref <{{.*}}, [[ARGS:[a-z0-9_]+]]: lit.ref <
# CHECK: [[ELEMENT:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$pack_element_
# CHECK-NOT: lit.var_decl () [] [mojito_var: mojito.var <"$pack_element_
# CHECK-NOT: mojito.ref_make ([[N]])
# CHECK: [[INT:[a-z0-9_]+]] = lit.ref_load ([[N]])
# CHECK-NOT: mojito.ref_make ([[N]])
# CHECK: lit.ref_store ([[INT]], [[ELEMENT]])
# CHECK-NEXT: [[ADDRESS:[a-z0-9_]+]] = mojito.ref_make ([[ELEMENT]])
# CHECK-NEXT: [[FIRST:[a-z0-9_]+]] = lit.ref_pack_create ([[ADDRESS]])
# CHECK-NEXT: [[WHOLE:[a-z0-9_]+]] = lit.ref_pack_concat ([[FIRST]], {{[a-z0-9_]+}})
# CHECK-NOT: mojito.ref_make ([[N]])
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"show_all"
# CHECK-NOT: mojito.ref_make ([[N]])
def concatenated_pack[*Ts: Writable](n: Int, *args: *Ts) -> Int:
    return show_all(n, *args)


# `external_call` hands the C function its loaded operands.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "external_operand"
# CHECK: [[VIEW:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"view"
# CHECK: [[LOADED:[a-z0-9_]+]] = lit.ref_load ([[VIEW]])
# CHECK-NEXT: [[LENGTH:[a-z0-9_]+]] = pop.external_call ([[LOADED]]) {{.*}}mojito.string <"strlen"
def external_operand(var text: String):
    var view = text.as_c_string_span()
    print(external_call["strlen", c_size_t](view))


# `input` takes its memory-only `prompt` by address, a named one where it lies
# and a literal's conversion in its call-result slot.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "prompts"
# CHECK: ^{{.*}}([[PROMPT:[a-z0-9_]+]]: lit.ref <
# CHECK: [[ADDRESS:[a-z0-9_]+]] = mojito.ref_make ([[PROMPT]])
# CHECK: kgen.call ([[ADDRESS]], {{.*}}) [] [callee: kgen.func_symbol <"__module$std$io$io$input"
# CHECK: [[CONVERTED:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"__module$std$string$String.__init__
# CHECK-NEXT: lit.ref_store ([[CONVERTED]], [[TMP:[a-z0-9_]+]])
# CHECK-NEXT: [[ADDRESS:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK: kgen.call ([[ADDRESS]], {{.*}}) [] [callee: kgen.func_symbol <"__module$std$io$io$input"
def prompts(prompt: String) raises:
    print(input(prompt))
    print(input("again? "))


struct Plain:
    @staticmethod
    def pick(count: Int) -> Int:
        return count * 10


struct Generic[T: Copyable & Movable & Deinitable]:
    @staticmethod
    def pick(count: Int) -> Int:
        return count * 10


# The type a static method is called on is no operand, and has no slot.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "static_receivers"
# CHECK-NOT: lit.var_decl
# CHECK: kgen.call ({{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"Plain.pick"
# CHECK-NOT: lit.var_decl
# CHECK: kgen.call ({{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"Generic.pick"
# CHECK-NOT: lit.var_decl
# CHECK: hlcf.return
def static_receivers() -> Int:
    return Plain.pick(4) + Generic[String].pick(5) + 1
