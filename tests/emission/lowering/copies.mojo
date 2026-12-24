# RUN: mojito emit-mir %s | FileCheck %s
# RUN: mojito emit-mir %s | mojito opt -elaborate-generators | FileCheck %s --check-prefix=CONCRETE

# A copy calls `__copyinit__` with a reference to the place it reads, as
# upstream's `copy: Self` takes the source's `!lit.ref`, and never with a
# loaded value. The initializers are `@no_inline`, so that their calls stay.

struct S(ImplicitlyCopyable, Movable):
    var v: Int

    @no_inline
    def __init__(out self, v: Int):
        self.v = v

    @no_inline
    def __init__(out self, *, copy: Self):
        self.v = copy.v

    def __lt__(self, o: Self) -> Bool:
        return self.v < o.v


@fieldwise_init
struct H(Movable):
    var s: S


@no_inline
def pair() -> Tuple[S, S]:
    return (S(1), S(2))


# Destructuring copies each element from its place in the tuple, which the
# elements' `ref` accessor names, and `var c = a` copies from `a`'s slot.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "destructured"
# CHECK: [[PAIR:[a-z0-9_]+]] = kgen.call () [] [callee: kgen.func_symbol <"pair"
# CHECK: pop.store ([[PAIR]], [[P:[a-z0-9_]+]])
# CHECK: [[STORAGE:[a-z0-9_]+]] = kgen.struct_gep ([[P]]) [] [index: builtin.integer <0: i64>]
# CHECK-NEXT: [[ELEMENT:[a-z0-9_]+]] = kgen.struct_gep ([[STORAGE]]) [] [index: builtin.integer <0: i64>]
# CHECK-NEXT: [[SOURCE:[a-z0-9_]+]] = mojito.pointer_convert ([[ELEMENT]])
# CHECK: kgen.call ([[SOURCE]], {{.*}}) [] [callee: kgen.func_symbol <"S.__copyinit__"
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = pop.load (
# CHECK: pop.store ([[VALUE]], [[A:[a-z0-9_]+]])
# CHECK: [[ELEMENT:[a-z0-9_]+]] = kgen.struct_gep ([[STORAGE]]) [] [index: builtin.integer <1: i64>]
# CHECK-NEXT: [[SOURCE:[a-z0-9_]+]] = mojito.pointer_convert ([[ELEMENT]])
# CHECK: kgen.call ([[SOURCE]], {{.*}}) [] [callee: kgen.func_symbol <"S.__copyinit__"
# CHECK: [[SOURCE:[a-z0-9_]+]] = mojito.pointer_convert ([[A]])
# CHECK: kgen.call ([[SOURCE]], {{.*}}) [] [callee: kgen.func_symbol <"S.__copyinit__"
# CHECK-NOT: [] [callee: kgen.func_symbol <"S.__copyinit__"
def destructured():
    var p = pair()
    var a, b = p
    var c = a
    print(a.v, b.v, c.v)


# A field read from a place is copied from that field, in a copy initializer
# (`self.c = copy.c`) and for a `var` argument (`own(h.c)`).
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Nested.__copyinit__"
# CHECK: ^{{.*}}([[OTHER:[a-z0-9_]+]]: kgen.pointer <
# CHECK-NEXT: [[FIELD:[a-z0-9_]+]] = kgen.struct_gep ([[OTHER]]) [] [index: builtin.integer <0: i64>]
# CHECK-NEXT: [[SOURCE:[a-z0-9_]+]] = mojito.pointer_convert ([[FIELD]])
# CHECK: kgen.call ([[SOURCE]], {{.*}}) [] [callee: kgen.func_symbol <"S.__copyinit__"
# CHECK-NOT: [] [callee: kgen.func_symbol <"S.__copyinit__"
struct Nested(Copyable):
    var c: S
    var n: Int

    def __init__(out self, var c: S):
        self.c = c^
        self.n = 0

    def __init__(out self, *, copy: Self):
        self.c = copy.c
        self.n = copy.n


@no_inline
def own(var x: S):
    print(x.v)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "argument"
# CHECK: ^{{.*}}([[H:[a-z0-9_]+]]: kgen.pointer <
# CHECK-NEXT: [[FIELD:[a-z0-9_]+]] = kgen.struct_gep ([[H]]) [] [index: builtin.integer <0: i64>]
# CHECK-NEXT: [[SOURCE:[a-z0-9_]+]] = mojito.pointer_convert ([[FIELD]])
# CHECK: kgen.call ([[SOURCE]], {{.*}}) [] [callee: kgen.func_symbol <"S.__copyinit__"
# CHECK-NEXT: [[VALUE:[a-z0-9_]+]] = pop.load (
# CHECK: kgen.call ([[VALUE]]) [] [callee: kgen.func_symbol <"own"
# CHECK-NOT: [] [callee: kgen.func_symbol <"S.__copyinit__"
def argument(h: Nested):
    own(h.c)


# The middle of a chained comparison is copied from its place after the first
# comparison, which may have written it: both take one reference to
# `holder.s`.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "chained"
# CHECK: kgen.call ({{[a-z0-9_]+}}, [[MIDDLE:[a-z0-9_]+]]) [] [callee: kgen.func_symbol <"S.__lt__"
# CHECK: kgen.call ([[MIDDLE]], {{.*}}) [] [callee: kgen.func_symbol <"S.__copyinit__"
# CHECK-NOT: [] [callee: kgen.func_symbol <"S.__copyinit__"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"S.__lt__"
# CHECK-NOT: [] [callee: kgen.func_symbol <"S.__copyinit__"
def chained():
    var k = S(1)
    var holder = H(S(2))
    var l = S(3)
    print(k < holder.s < l)


# `max(1, 2, 3)` passes its pack whole at the collector. An instance makes its
# `read x: T` operand register-passable, and `lower-arg-conventions` loads it
# all the same, as upstream's pass loads every such argument, so the
# `@always_inline` callee is spliced and no call of it is left.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "spread"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"{{[^"]*}}$math$max$
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"{{[^"]*}}$math$min$
# CONCRETE-LABEL: kgen.func {{.*}}mojito_symbol: builtin.string "spread"
# CONCRETE-NOT: kgen.func_symbol <"{{[^"]*}}$math$m{{ax|in}}$
@no_inline
def spread(n: Int):
    print(max(1, 2, 3), min(n, 3, 9))


def main():
    destructured()
    argument(Nested(S(5)))
    chained()
    spread(4)
