# RUN: mojito import-mojo %s | FileCheck %s

# A subscript of a type that declares a `__setitem__` is an lvalue where it is only
# read, as upstream's `SubscriptDLValue` is: its consumer calls the getter, after its
# other operands. A consumer that gives it a destination calls the getter where it
# is written, and so does a type with no setter.


struct Counts(Movable):
    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, i: Int) -> Int:
        return i

    def __setitem__(mut self, i: Int, n: Int):
        self.n = n


struct Alone(Movable):
    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, i: Int) -> Int:
        return i


def idx(i: Int) -> Int:
    return i


def rhs(i: Int) -> Int:
    return i


def both(a: Int, b: Int):
    pass


# The getter is called with the other arguments evaluated.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "argument"
# CHECK: [[AT:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"idx"
# CHECK: [[SECOND:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"rhs"
# CHECK: [[READ:[a-z0-9_]+]] = kgen.call ({{.*}}, [[AT]]) [] [callee: kgen.func_symbol <"Counts.__getitem__"
# CHECK: {{.*}} = kgen.call ([[READ]], [[SECOND]]) [] [callee: kgen.func_symbol <"both"
def argument(counts: Counts):
    both(counts[idx(1)], rhs(2))


# A type with no setter.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "alone"
# CHECK: [[READ:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Alone.__getitem__"
# CHECK: [[SECOND:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"rhs"
# CHECK: {{.*}} = kgen.call ([[READ]], [[SECOND]]) [] [callee: kgen.func_symbol <"both"
def alone(alone: Alone):
    both(alone[idx(1)], rhs(2))


# A middle operand is evaluated once and loaded for each link.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "chain"
# CHECK: [[FIRST:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"idx"
# CHECK: {{.*}} = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"idx"
# CHECK: [[READ:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Counts.__getitem__"
# CHECK: [[TEST:[a-z0-9_]+]] = kgen.call ([[FIRST]], [[READ]]) [] [callee: kgen.func_symbol <"SIMD.__lt__"
# CHECK: [[AGAIN:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Counts.__getitem__"
# CHECK: hlcf.if ([[TEST]])
# CHECK: [[LAST:[a-z0-9_]+]] = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"rhs"
# CHECK: {{.*}} = kgen.call ([[AGAIN]], [[LAST]]) [] [callee: kgen.func_symbol <"SIMD.__lt__"
def chain(counts: Counts) -> Bool:
    return idx(0) < counts[idx(1)] < rhs(2)


# An element of a display whose type its elements decide.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "inferred"
# CHECK: {{.*}} = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"idx"
# CHECK: {{.*}} = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"rhs"
# CHECK: {{.*}} = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Counts.__getitem__"
def inferred(counts: Counts):
    var pair = (counts[idx(1)], rhs(2))
    _ = pair


# An element of a display at a known type.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "destined"
# CHECK: {{.*}} = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"idx"
# CHECK: {{.*}} = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"Counts.__getitem__"
# CHECK: {{.*}} = kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"rhs"
def destined(counts: Counts):
    var pair: Tuple[Int, Int] = (counts[idx(1)], rhs(2))
    _ = pair


def main():
    pass
