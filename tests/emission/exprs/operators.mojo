# RUN: mojito import-mojo %s | FileCheck %s

# An operator is a call of the dunder its operands select: a struct's own,
# `SIMD`'s for a scalar, or a requirement of a bound. It passes its operands as
# the spelled call would.


struct Scaled(ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __add__(self, o: Int) -> Int:
        return self.v + o

    def __lt__(self, o: Self) -> Bool:
        return self.v < o.v


# A struct's only `__add__` is named, as one of several would be.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "additions"
# CHECK: ^{{.*}}([[S:[a-z0-9_]+]]: lit.ref <{{.*}}, [[N:[a-z0-9_]+]]: lit.ref <
# CHECK: [[LHS:[a-z0-9_]+]] = mojito.ref_make ([[S]])
# CHECK: kgen.call ([[LHS]], {{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"Scaled.__add__"
# CHECK: [[LHS:[a-z0-9_]+]] = lit.ref_load ([[N]])
# CHECK: kgen.call ([[LHS]], {{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"SIMD.__add__"
def additions(s: Scaled, n: Int):
    print(s + 1)
    print(n + 2)


struct Consumed(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __sub__(deinit self, o: Int) -> Int:
        return self.v - o

    def __neg__(deinit self) -> Int:
        return -self.v


# A `deinit self` operator takes the address of the storage it consumes, a
# temporary's slot or the place `^` names.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "consuming_operators"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"Consumed"
# CHECK: [[N:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"n"
# CHECK-NOT: lit.load_consume ([[N]])
# CHECK-NOT: lit.load_consume ([[TMP]])
# CHECK: [[LHS:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NOT: lit.load_consume ([[N]])
# CHECK-NOT: lit.load_consume ([[TMP]])
# CHECK: kgen.call ([[LHS]], {{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"Consumed.__sub__"
# CHECK-NOT: lit.load_consume ([[N]])
# CHECK-NOT: lit.load_consume ([[TMP]])
# CHECK: [[OPERAND:[a-z0-9_]+]] = mojito.ref_make ([[N]])
# CHECK-NEXT: {{.*}} = kgen.call ([[OPERAND]]) [] [callee: kgen.func_symbol <"Consumed.__neg__"
# CHECK-NOT: lit.load_consume ([[N]])
# CHECK-NOT: lit.load_consume ([[TMP]])
def consuming_operators():
    print(Consumed(3) - 1)
    var n = Consumed(3)
    print(-(n^))


trait Addy:
    def __add__(self, other: Self) -> Self:
        ...

    def __neg__(self) -> Self:
        ...


# Over a bound an operator calls the requirement its trait declares.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "bound_operators"
# CHECK: ^{{.*}}([[A:[a-z0-9_]+]]: lit.ref <{{.*}}, [[B:[a-z0-9_]+]]: lit.ref <
# CHECK: [[LHS:[a-z0-9_]+]] = mojito.ref_make ([[A]])
# CHECK-NEXT: [[RHS:[a-z0-9_]+]] = mojito.ref_make ([[B]])
# CHECK-NEXT: [[SUM:[a-z0-9_]+]] = kgen.call_param ([[LHS]], [[RHS]]) [] [callee: kgen.get_witness <{{.*}}, "Addy", "__trait_dispatch.__add__$ov$Self"
# CHECK-NEXT: lit.ref_store ([[SUM]], [[TMP:[a-z0-9_]+]])
# CHECK-NEXT: [[OPERAND:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: [[RESULT:[a-z0-9_]+]] = kgen.call_param ([[OPERAND]]) [] [callee: kgen.get_witness <{{.*}}, "Addy", "__trait_dispatch.__neg__$ov$"
# CHECK-NEXT: hlcf.return [[RESULT]]
def bound_operators[T: Addy & Deinitable](a: T, b: T) -> T:
    return -(a + b)


# A `Comparable` bound finds `__eq__` in the `Equatable` it refines, and the
# witness names the trait that declares it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "bound_comparisons"
# CHECK: ^{{.*}}([[A:[a-z0-9_]+]]: lit.ref <{{.*}}, [[B:[a-z0-9_]+]]: lit.ref <
# CHECK: [[LHS:[a-z0-9_]+]] = mojito.ref_make ([[A]])
# CHECK-NEXT: [[RHS:[a-z0-9_]+]] = mojito.ref_make ([[B]])
# CHECK-NEXT: {{.*}} = kgen.call_param ([[LHS]], [[RHS]]) [] [callee: kgen.get_witness <{{.*}}, "Comparable", "__trait_dispatch.__lt__$ov$Self"
# CHECK: [[LHS:[a-z0-9_]+]] = mojito.ref_make ([[A]])
# CHECK-NEXT: [[RHS:[a-z0-9_]+]] = mojito.ref_make ([[B]])
# CHECK-NEXT: {{.*}} = kgen.call_param ([[LHS]], [[RHS]]) [] [callee: kgen.get_witness <{{.*}}, "Equatable", "__trait_dispatch.__eq__$ov$Self"
def bound_comparisons[T: Comparable](a: T, b: T) -> Bool:
    return a < b and a == b


# Each link of a chained comparison is a call too, the later one in the `if`
# on the one before it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "struct_chain"
# CHECK: [[FIRST:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Scaled.__lt__"
# CHECK-NOT: kgen.func_symbol <"Scaled.__lt__"
# CHECK: = hlcf.if ([[FIRST]])
# CHECK: [[SECOND:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Scaled.__lt__"
# CHECK-NEXT: hlcf.yield ([[SECOND]])
# CHECK-NOT: kgen.func_symbol <"Scaled.__lt__"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "scalar_chain"
# CHECK: [[FIRST:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"SIMD.__lt__"
# CHECK-NOT: kgen.func_symbol <"SIMD.__lt__"
# CHECK: = hlcf.if ([[FIRST]])
# CHECK: [[SECOND:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"SIMD.__lt__"
# CHECK-NEXT: hlcf.yield ([[SECOND]])
# CHECK-NOT: kgen.func_symbol <"SIMD.__lt__"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "bound_chain"
# CHECK: [[FIRST:[a-z0-9_]+]] = kgen.call_param ({{.*}}) [] [callee: kgen.get_witness <{{.*}}, "Comparable", "__trait_dispatch.__lt__$ov$Self"
# CHECK: = hlcf.if ([[FIRST]])
# CHECK: [[SECOND:[a-z0-9_]+]] = kgen.call_param ({{.*}}) [] [callee: kgen.get_witness <{{.*}}, "Comparable", "__trait_dispatch.__lt__$ov$Self"
# CHECK-NEXT: hlcf.yield ([[SECOND]])
def struct_chain(a: Scaled, b: Scaled, c: Scaled) -> Bool:
    return a < b < c


def scalar_chain(n: Int) -> Bool:
    return 0 < n < 2


def bound_chain[
    T: Comparable & ImplicitlyCopyable & Deinitable
](a: T, b: T, c: T) -> Bool:
    return a < b < c


# A link takes a memory-only operand where it lies. The middle one is read
# once, for the copy the second link takes.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "addressed_chain"
# CHECK: ^{{.*}}([[A:[a-z0-9_]+]]: lit.ref <{{.*}}, [[B:[a-z0-9_]+]]: lit.ref <{{.*}}, [[C:[a-z0-9_]+]]: lit.ref <
# CHECK: [[MIDDLE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$chain_middle_
# CHECK-NOT: lit.ref_load
# CHECK: [[LHS:[a-z0-9_]+]] = mojito.ref_make ([[A]])
# CHECK-NEXT: [[RHS:[a-z0-9_]+]] = mojito.ref_make ([[B]])
# CHECK-NEXT: [[FIRST:[a-z0-9_]+]] = kgen.call ([[LHS]], [[RHS]]) [] [callee: kgen.func_symbol <"__module$std$string$String.__lt__
# CHECK-NEXT: [[READ:[a-z0-9_]+]] = lit.ref_load ([[B]])
# CHECK-NEXT: [[COPY:[a-z0-9_]+]] = mojito.value_copy ([[READ]])
# CHECK-NEXT: lit.ref_store ([[COPY]], [[MIDDLE]])
# CHECK-NOT: lit.ref_load
# CHECK: = hlcf.if ([[FIRST]])
# CHECK-NOT: lit.ref_load
# CHECK: [[LHS:[a-z0-9_]+]] = mojito.ref_make ([[MIDDLE]])
# CHECK-NEXT: [[RHS:[a-z0-9_]+]] = mojito.ref_make ([[C]])
# CHECK-NEXT: {{.*}} = kgen.call ([[LHS]], [[RHS]]) [] [callee: kgen.func_symbol <"__module$std$string$String.__le__
# CHECK-NOT: lit.ref_load
# CHECK-NOT: mojito.ref_make
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "side"
def addressed_chain(a: String, b: String, c: String) -> Bool:
    return a < b <= c


def side(n: Int) -> Int:
    return n


# A register-passable middle that is computed is passed on by value: it lies
# in no slot, and has no address.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "computed_chain"
# CHECK-NOT: mojito.ref_make
# CHECK-NOT: lit.ref_store
# CHECK: [[SUM:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"SIMD.__add__"
# CHECK-NOT: mojito.ref_make
# CHECK-NOT: lit.ref_store
# CHECK: kgen.call ({{[a-z0-9_]+}}, [[SUM]]) [] [callee: kgen.func_symbol <"SIMD.__gt__
# CHECK-NOT: mojito.ref_make
# CHECK-NOT: lit.ref_store
# CHECK: [[SIDE:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"side"
# CHECK-NEXT: {{.*}} = kgen.call ([[SUM]], [[SIDE]]) [] [callee: kgen.func_symbol <"SIMD.__lt__"
# CHECK-NOT: mojito.ref_make
# CHECK-NOT: lit.ref_store
# CHECK: kgen.call ([[SIDE]], {{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"SIMD.__lt__"
# CHECK-NOT: mojito.ref_make
# CHECK-NOT: lit.ref_store
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Doubler.__call__"
def computed_chain(m: Int, k: Int) -> Bool:
    return m > k + 50 < side(9) < 1000


@fieldwise_init
struct Doubler(def(Int) -> Int, ImplicitlyCopyable):
    var gain: Int

    def __call__(self, x: Int) -> Int:
        return x * self.gain


@fieldwise_init
struct Container(Copyable):
    var first: Doubler

    def __getitem__(self, index: Int) raises -> Doubler:
        if index != 0:
            raise Error("index out of range")
        return self.first


@fieldwise_init
struct Grid(Copyable):
    var first: Doubler

    def __getitem__(self, row: Int, column: Int) -> Doubler:
        return self.first


# `c[0](3)` is `c[0].__call__(3)`: the getter's call, then the element's. What
# the getter raises is the getter's call's alone. The element is read once its
# arguments are built.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "raising_element_call"
# CHECK: [[ERROR:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$error"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"Doubler"
# CHECK: [[RAISED:[a-z0-9_]+]], [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{[a-z0-9_]+}}, {{[a-z0-9_]+}}, [[ERROR]]) [] [callee: kgen.func_symbol <"Container.__getitem__"
# CHECK-NEXT: hlcf.if ([[RAISED]])
# CHECK: lit.ref_store ([[ELEMENT]], [[TMP]])
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: {{^ *[a-z0-9_]+}} = kgen.call ([[RECEIVER]], {{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"Doubler.__call__"
def raising_element_call(c: Container) raises -> Int:
    return c[0](3)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "element_call"
# CHECK: [[TMP:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"$call_result_tmp_{{.*}}lit.struct <"Doubler"
# CHECK: [[ELEMENT:[a-z0-9_]+]] = kgen.call ({{[a-z0-9_]+}}, {{[a-z0-9_]+}}, {{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"Grid.__getitem__"
# CHECK-NEXT: lit.ref_store ([[ELEMENT]], [[TMP]])
# CHECK: [[RECEIVER:[a-z0-9_]+]] = mojito.ref_make ([[TMP]])
# CHECK-NEXT: kgen.call ([[RECEIVER]], {{[a-z0-9_]+}}) [] [callee: kgen.func_symbol <"Doubler.__call__"
def element_call(g: Grid) -> Int:
    return g[1, 1](4)
