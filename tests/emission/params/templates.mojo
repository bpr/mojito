# RUN: mojito import-mojo %s | FileCheck %s

# A generic function is one generator, which each call names with its
# arguments. The elaborator makes the instances, so the emitter's module holds
# no clone of one, which would be named by it and a `$`.

from std.iter import Iterable
from std.memory import forget_deinit


# CHECK-NOT: mojito_symbol: builtin.string "identity$
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "identity"
# CHECK-NOT: mojito_symbol: builtin.string "identity$
def identity[T: ImplicitlyCopyable & Movable](x: T) -> T:
    return x


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "calls_a_template"
# CHECK-NOT: mojito_symbol: builtin.string "calls_a_template$
# CHECK-NOT: mojito_symbol: builtin.string "identity$
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"identity", [Ty(kgen.param <{{.*}}<"calls_a_template", 0, "T">
# CHECK-NOT: mojito_symbol: builtin.string "calls_a_template$
# CHECK-NOT: mojito_symbol: builtin.string "identity$
def calls_a_template[T: ImplicitlyCopyable & Movable](x: T) -> T:
    return identity(x)


# A `comptime for` calls it at a type of its own in each step, from one call.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "each_element"
# CHECK-NOT: mojito_symbol: builtin.string "identity$
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"identity", [Ty(kgen.param <Expr(
# CHECK-NOT: kgen.func_symbol <"identity"
# CHECK-NOT: mojito_symbol: builtin.string "identity$
def each_element[
    *Ts: ImplicitlyCopyable & Writable & Deinitable
](*args: *Ts):
    comptime for i in range(Ts.length):
        print(identity(args[i]))


# A loop over a bound's iterator dispatches to the `__iter__` and `__next__` it
# requires. `__iter__(ref self)` binds its implicit pair, the mutability and
# the origin of `items`, as a call spelled `items.__iter__()` does. A
# `__next__` that returns a reference has its result copied, which the call
# records for the elaborator.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "count"
# CHECK-NOT: mojito_symbol: builtin.string "count$
# CHECK: ^{{.*}}([[ITEMS:[a-z0-9_]+]]: lit.ref <
# CHECK: [[SOURCE:[a-z0-9_]+]] = mojito.ref_make ([[ITEMS]])
# CHECK-NEXT: lit.ref_store ([[SOURCE]], {{[a-z0-9_]+}})
# CHECK: [[SELF:[a-z0-9_]+]] = mojito.ref_make ([[ITEMS]])
# CHECK: [[ITERATOR:[a-z0-9_]+]] = kgen.call_param ([[SELF]]) [] [callee: kgen.get_witness <{{.*}}, "__module$std$iter$Iterable", "__trait_dispatch.__iter__$ov$SelfRef"{{.*}}mojito.call_param <{{.*}}<[<"$self_is_mut", Inferred, NotVararg, Absent>, <"$self_is_origin", Inferred, NotVararg, Absent>] {}>, {{.*}}[Val(mojito.param <{{.*}}Constant(Simd<bool [Bool(false)]>)>), Origin<mojito.local_origin <{{[0-9]+}}> : lit.origin <Known(false)>>], Absent, []>]
# CHECK-NEXT: lit.ref_store ([[ITERATOR]], [[SLOT:[a-z0-9_]+]])
# CHECK: [[STEPPED:[a-z0-9_]+]] = mojito.ref_make ([[SLOT]])
# CHECK: kgen.call_param ([[STEPPED]], {{[a-z0-9_]+}}) [] [callee: kgen.get_witness <{{.*}}, "__module$std$iter$Iterator", "__trait_dispatch.__next__$ov$"{{.*}}CopyIteratorReference(
# CHECK-NOT: mojito_symbol: builtin.string "count$
def count[C: Iterable](items: C) -> Int:
    var n = 0
    for var item in items:
        n += 1
        forget_deinit(item^)
    return n


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "count_each"
# CHECK-NOT: mojito_symbol: builtin.string "count$
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"count", [Ty(
# CHECK-NOT: mojito_symbol: builtin.string "count$
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "uses"
# CHECK-NOT: mojito_symbol: builtin.string "count$
# CHECK-NOT: mojito_symbol: builtin.string "identity$
# CHECK-NOT: mojito_symbol: builtin.string "calls_a_template$
# CHECK: hlcf.return
# CHECK-NOT: mojito_symbol: builtin.string "count$
# CHECK-NOT: mojito_symbol: builtin.string "identity$
# CHECK-NOT: mojito_symbol: builtin.string "calls_a_template$
def count_each[
    *Ts: ImplicitlyCopyable & Writable & Deinitable
](*args: *Ts):
    comptime for i in range(Ts.length):
        print(count([args[i], args[i]]))


def uses():
    print(identity(2))
    print(calls_a_template(7))
    each_element(1, "s")
    count_each(1, True)
