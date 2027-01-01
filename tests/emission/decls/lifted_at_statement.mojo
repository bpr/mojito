# A function lifted for a compile-time expression is taken where the walk
# reaches the expression, so a body's stand in the order of its statements,
# ahead of the body: here the iterator of a `comptime for`, a display bound
# after it, and a display in the `elif` condition after the suite that binds it.

# RUN: mojito import-mojo %s | FileCheck %s


def constant[k: Int]() -> Int:
    return k


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "$comptime$ordered$c0"
# CHECK-SAME: __module$std$range$_ZeroStartingRange"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "$comptime$ordered$c1"
# CHECK: pop.int_literal <7>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "$comptime$ordered$c2"
# CHECK: pop.int_literal <9>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "ordered"
def ordered[n: Int](x: Int) -> Int:
    comptime for i in range(n):
        print(i)
    if x == n:
        comptime listed = [n, 7]
        return constant[listed[1]]()
    elif x == constant[[n, 9][1]]():
        return 2
    return 3


def main():
    print(ordered[3](3), ordered[3](9), ordered[3](5))
