# RUN: mojito import-mojo %s | FileCheck %s

# The type a signature gives an argument passed by address: a `!lit.ref` over
# an implicit origin of the signature, `Implicit<0, k>` for the `k`-th
# argument that has one.


struct Mem:
    var x: Int

    def __init__(out self):
        self.x = 0

    # A `mut` receiver leads the origins.
    # CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "Mem.put"
    # CHECK-SAME: kgen.func <builtin.function <(lit.ref <kgen.param <SelfType>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Mem" []>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>)
    def put(mut self, other: Mem):
        pass


# A `read` argument in a register is typed by its value and has none. A
# consumed one of a memory-only type is typed over a mutable one.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "order"
# CHECK-SAME: kgen.func <builtin.function <(kgen.dtype , lit.ref <lit.struct <"Mem" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Mem" []>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Mem" []>, lit.implicit_origin_ref <0, 2> : lit.origin <Known(false)>, Known(0)>)
def order(n: __mlir_type.`!kgen.dtype`, var a: Mem, mut b: Mem, c: Mem):
    pass


# A `ref` clause naming an argument that is no `ref` itself is over that
# argument's implicit origin, and as mutable as the argument. The `ref`
# argument has none of its own.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "named"
# CHECK-SAME: lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Mem" []>, lit.implicit_origin_ref <0, 0> : lit.origin <Known(true)>, Known(0)>, lit.ref <lit.struct <"Mem" []>, lit.implicit_origin_ref <0, 1> : lit.origin <Known(false)>, Known(0)>)
def named(mut a: Mem, ref [a] b: Mem, c: Mem):
    pass


def main():
    pass
