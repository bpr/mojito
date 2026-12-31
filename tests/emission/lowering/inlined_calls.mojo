# RUN: mojito emit-mir %s | FileCheck %s

# What the passes before the elaborator leave of a call.


@always_inline("nodebug")
def apply[f: def(Int) thin -> Int](x: Int) -> Int:
    return f(x)


@always_inline("nodebug")
def double(x: Int) -> Int:
    return x * 2


# `canonicalize` folds a call of a constant function to a direct one, as
# upstream's `CallParamOp` canonicalizer does, so the next inlining takes
# `double` too, whose generator is then dead. `plain` stays a direct call.
# CHECK-NOT: mojito_symbol: builtin.string "double"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "plain"
@no_inline
def plain(x: Int) -> Int:
    return x + 1


# CHECK-NOT: mojito_symbol: builtin.string "double"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "known_callees"
# CHECK-NOT: kgen.call
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"plain"
# CHECK-NOT: kgen.call
# CHECK: hlcf.return
@no_inline
def known_callees(x: Int) -> Int:
    return apply[double](x) + apply[plain](x)


# `byte_length` never reads its receiver, so a call of it names the package's
# clone without one, which is spliced and folded: no call of either is left.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "literal_length"
# CHECK: ^{{[a-z0-9]+}}()
# CHECK-NEXT: [[LENGTH:[a-z0-9_]+]] = kgen.param_constant {{.*}}[value: kgen.simd <2 : {{.*}}>]
# CHECK-NEXT: hlcf.return [[LENGTH]]
@no_inline
def literal_length() -> Int:
    return "ab".byte_length()


# The untaken arm of a `comptime if False` alone reads `n`, so
# `remove-unused-params` records it as removed.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "untaken"
# CHECK-SAME: mojito_body: mojito.body <Absent, [<"untaken", 0>], [], [], []>
# CHECK: ^{{[a-z0-9]+}}()
# CHECK-NEXT: [[THREE:[a-z0-9_]+]] = kgen.param_constant {{.*}}[value: kgen.simd <3 : {{.*}}>]
# CHECK-NEXT: hlcf.return [[THREE]]
@no_inline
def untaken[n: Int]() -> Int:
    comptime if False:
        comptime k = n * 2
        return k
    return 3


def main():
    _ = known_callees(1)
    _ = literal_length()
    _ = untaken[1]() + untaken[2]()
