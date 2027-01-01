# RUN: mojito import-mojo %s | FileCheck %s

# What a declaration's slot holds: its type, and when it is defined.


# An argument's slot has the parameter's type, and an annotated variable's has
# the annotation's: the literal is stored as a `Float64`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "widen"
# CHECK-SAME: functionType: builtin.type builtin.function <(lit.ref <lit.struct <"SIMD" [{{.*}}kgen.dtype_constant <uint>
# CHECK: [[Y:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"y", {{.*}}lit.ref <lit.struct <"SIMD" [{{.*}}kgen.dtype_constant <float64>
# CHECK: [[THREE:[a-z0-9_]+]] = kgen.struct_create ({{.*}}) {{.*}}-> (lit.struct <"SIMD" [{{.*}}kgen.dtype_constant <float64>
# CHECK-NEXT: lit.ref_store ([[THREE]], [[Y]])
def widen(x: UInt):
    var y: Float64 = 3
    print(x, y)


def choose(ref left: Int, ref right: Int, first: Bool) -> ref[left, right] Int:
    if first:
        return left
    return right


# A `ref` bound to a reference into one of two places is a slot holding the
# reference, and a store through it leaves the slot's type alone.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "union_reference"
# CHECK: [[SELECTED:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"selected", true>]: <() -> (lit.ref <lit.ref <
# CHECK: [[RESULT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"choose"
# CHECK-NEXT: lit.ref_store ([[RESULT]], [[SELECTED]])
# CHECK: [[THROUGH:[a-z0-9_]+]] = mojito.ref_make ([[SELECTED]])
# CHECK-NEXT: lit.ref_store ({{.*}}, [[THROUGH]])
def union_reference():
    var left = 1
    var right = 2
    ref selected = choose(left, right, False)
    selected = 9
    print(left, right)


# A value binder has no slot: each read of it is its constant.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "value_binder"
# CHECK: ^{{.*}}():
# CHECK-NEXT: [[N:[a-z0-9_]+]] = kgen.param_constant {{.*}}kgen.param_decl_ref <"value_binder", 0, "n">
# CHECK-NEXT: hlcf.return [[N]]
def value_binder[n: Int]() -> Int:
    return n


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "generic_value_binder"
# CHECK: ^{{.*}}():
# CHECK-NEXT: [[V:[a-z0-9_]+]] = kgen.param_constant {{.*}}kgen.param_decl_ref <"generic_value_binder", 1, "v">
# CHECK-NEXT: hlcf.return [[V]]
def generic_value_binder[T: Copyable & ImplicitlyCopyable, v: T]() -> T:
    return v


# A declaration with no value defines nothing before its first assignment,
# the slot's one store.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "uninitialized"
# CHECK: [[A:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"a", {{.*}}lit.ref <lit.struct <"SIMD"
# CHECK: mojito.var_declare ([[A]])
# CHECK-NEXT: kgen.param_constant {{.*}}pop.int_literal <1>
# CHECK-NEXT: mojito.literal_materialize
# CHECK-NEXT: [[ONE:[a-z0-9_]+]] = kgen.struct_create
# CHECK-NEXT: mojito.interiors_invalidate ([[A]])
# CHECK-NEXT: lit.ref_store ([[ONE]], [[A]])
# CHECK-NOT: lit.ref_store ({{.*}}, [[A]])
def uninitialized():
    var a: Int
    a = 1
    print(a)


struct M(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


def take(var s: M):
    pass


# `take(x^)` hands `x`'s storage to the owned parameter; `var b = a^` moves
# `a` into new storage.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "transfers"
# CHECK: [[X:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"x"
# CHECK: [[A:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"a"
# CHECK: [[B:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"b"
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.load_consume ([[X]]) {{.*}}var_use <Forward,
# CHECK-NEXT: kgen.call ([[VALUE]]) [] [callee: kgen.func_symbol <"take"
# CHECK: [[VALUE:[a-z0-9_]+]] = lit.load_consume ([[A]]) {{.*}}var_use <Move,
# CHECK-NEXT: lit.ref_store ([[VALUE]], [[B]])
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = lit.load_consume ([[B]]) {{.*}}var_use <Forward,
# CHECK-NEXT: kgen.call ([[VALUE]]) [] [callee: kgen.func_symbol <"take"
def transfers():
    var x = M(1)
    take(x^)
    var a = M(2)
    var b = a^
    take(b^)


# `out self: W[2]` types the body's receiver `W[2]`, as upstream's argument
# is; an unrefined `out self` keeps the generic `W[n]`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "W.__init__$ov$Int"
# CHECK: ^{{.*}}lit.ref <lit.struct <"W" [Val(kgen.param_decl_ref <"W", 0, "n"> : {{.*}})]>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "W.__init__$ov$Int$kw$whole"
# CHECK: ^{{.*}}lit.ref <lit.struct <"W" [Val(kgen.simd <2 : {{.*}}>)]>
struct W[n: Int](Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self: W[2], *, whole: Int):
        self = W[2](whole + 500)


struct Held(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def view(ref self) -> ref[self.v] Int:
        return self.v


# Each slot is declared where the statement that makes it stands: the
# temporary a `ref` keeps before the `var` after it, and a loop's own slots
# before its body's.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "declaration_order"
# CHECK: mojito.var <"kept"
# CHECK: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"Held"
# CHECK: mojito.var <"after"
# CHECK: mojito.var <"$iter{{[0-9]+}}"
# CHECK: mojito.var <"$iterobj
# CHECK: mojito.var <"i"
# CHECK: mojito.var <"within"
# CHECK: mojito.var <"last"
def declaration_order():
    ref kept = Held(1).view()
    var after = Held(2)
    for i in range(3):
        var within = Held(i)
        print(within.v)
    var last = Held(kept + after.v)
    print(last.v)
