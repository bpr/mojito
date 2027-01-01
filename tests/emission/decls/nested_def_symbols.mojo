# A closure is declared while the closure around it is open, and keeps the
# check's name of a capture-free `def` beside it until the outer one closes. Its
# signature and its default then name the lifted function, as the calls do.

# RUN: mojito import-mojo %s | FileCheck %s


struct Holder[f: def(Int) thin -> Int](Copyable, Movable):
    var v: Int

    @implicit
    def __init__(out self, v: Int):
        self.v = v


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "defaulted$outer$__storage.outer"
# CHECK: kgen.call {{.*}}"Holder.__init__", [Val(kgen.func_symbol <"defaulted$outer$ov$Int$helper$ov$Int", []>
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "defaulted$outer$ov$Int$inner$__storage.inner"
# CHECK-SAME: lit.struct <"Holder" [Val(kgen.func_symbol <"defaulted$outer$ov$Int$helper$ov$Int", []>
# CHECK-SAME: Argument(Construct<"Holder.__init__", Int("4"), {{.*}} [Val(kgen.func_symbol <"defaulted$outer$ov$Int$helper$ov$Int", []>
def defaulted():
    var k = 3

    def outer(x: Int) {imm k}:
        def helper(y: Int) -> Int:
            return y * 2

        def inner(h: Holder[helper] = 4) {imm k} -> Int:
            return h.v + k

        print(inner())

    outer(4)


def main():
    defaulted()
