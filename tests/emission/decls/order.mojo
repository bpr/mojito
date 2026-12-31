# RUN: mojito import-mojo %s | FileCheck %s


def g[f: def() thin -> Int]() -> Int:
    return f()


def apply[F: def(Int) -> Int](f: F, x: Int) -> Int:
    return f(x)


# A closure's functions stand at its declaration's place, not where it is
# read: the nested `def`s first, `inner` within `cap`, and then each lambda in
# the order the text holds them.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "outer"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "outer$ten"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "outer$cap$__storage.__init__"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "outer$cap$__storage.__call__"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "outer$cap$__storage.cap"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "outer$cap$__storage.cap$inner"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "outer$cap$__storage.cap$$lambda$
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "outer$$lambda$
# CHECK: pop.int_literal <3>)]> | Constant(Struct<"IntLiteral"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "outer$$lambda$
# CHECK-NOT: pop.int_literal <3>
def outer[n: Int](k: Int) -> Int:
    def ten() -> Int:
        return n * 10

    def cap(x: Int) {var k} -> Int:
        def inner(y: Int) -> Int:
            return y + n

        return apply(lambda (y: Int) -> Int: y + 1, x) + inner(k)

    var total = g[ten]() + g[lambda -> Int: n + 3]()
    return total + apply(lambda (x: Int) -> Int: x + n, 2) + cap(1)


# A struct's methods stand in the order it declares them.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Held.__init__"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Held.get"
struct Held:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def get(self) -> Int:
        return self.x


# A nested `def` stands between the lambdas the text holds before and after it.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "main"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "main$$lambda$
# CHECK: pop.int_literal <5>)]> | Constant(Struct<"IntLiteral"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "main$seven"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "main$$lambda$
# CHECK: pop.int_literal <3>)]> | Constant(Struct<"IntLiteral"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "__toplevel__"
def main():
    print(g[lambda -> Int: 5]())

    def seven() -> Int:
        return 7

    print(g[seven](), g[lambda -> Int: 3](), Held(1).get())
