# A `pop.array` op loads each element or array operand's bits, as the pin's
# emitter does: a named operand of a concrete type is read where it lies
# with no copy, a temporary ends right after its load, before the next
# operand runs, and an element type parameter's operand is copied. An
# element `get` reads out is an owned value, destroyed when its reader is
# done with it, but an op nothing reads is erased with its result, and a
# `get` of a `repeat` is the repeated value itself.
struct R(ImplicitlyCopyable, RegisterPassable):
    var x: Int

    def __init__(out self, x: Int):
        print("new", x)
        self.x = x

    def __init__(out self, *, copy: Self):
        print("copy", copy.x)
        self.x = copy.x + 100

    def __deinit__(deinit self):
        print("del", self.x)


struct W[T: ImplicitlyCopyable & Deinitable & RegisterPassable](
    ImplicitlyCopyable, RegisterPassable
):
    var t: Self.T
    var n: Int

    def __init__(out self, var t: Self.T, n: Int):
        self.t = t^
        self.n = n

    def __init__(out self, *, copy: Self):
        print("wcopy", copy.n)
        self.t = copy.t
        self.n = copy.n + 100

    def __deinit__(deinit self):
        print("wdel", self.n)


comptime Arr = __mlir_type[`!pop.array<2, `, R, `>`]


def read_param(r: R):
    var arr = __mlir_op.`pop.array.repeat`[_type=Arr](r)
    print("read built")
    _ = arr


def generic[T: ImplicitlyCopyable & Deinitable & RegisterPassable](t: T):
    var arr = __mlir_op.`pop.array.repeat`[
        _type=__mlir_type[`!pop.array<2, `, T, `>`]
    ](t)
    print("generic built")
    _ = arr


def generic_struct[T: ImplicitlyCopyable & Deinitable & RegisterPassable](
    w: W[T],
):
    var arr = __mlir_op.`pop.array.repeat`[
        _type=__mlir_type[`!pop.array<2, `, W[T], `>`]
    ](w)
    print("generic struct built")
    _ = arr


def show(r: R):
    print("show", r.x)


def main():
    var r = R(3)
    var arr = __mlir_op.`pop.array.repeat`[_type=Arr](r)
    print("built", r.x)
    _ = arr
    print("--")
    read_param(R(4))
    print("--")
    generic(R(5))
    print("--")
    generic_struct(W[Int](1, 2))
    print("--")
    var a2 = __mlir_op.`pop.array.replace`[
        _type=Arr, index=Int(0).__mlir_index__()
    ](R(9), __mlir_op.`pop.array.repeat`[_type=Arr](R(8)))
    print("--")
    _ = __mlir_op.`pop.array.get`[_type=R, index=Int(0).__mlir_index__()](a2)
    _ = __mlir_op.`pop.array.repeat`[_type=Arr](R(11))
    print("--")
    show(__mlir_op.`pop.array.get`[_type=R, index=Int(0).__mlir_index__()](a2))
    print(__mlir_op.`pop.array.get`[_type=R, index=Int(1).__mlir_index__()](a2).x)
    print("--")
    var b = __mlir_op.`pop.array.get`[_type=R, index=Int(1).__mlir_index__()](
        __mlir_op.`pop.array.repeat`[_type=Arr](R(7))
    )
    print("bound")
    b.x = 70
    print(b.x)
    var s = R(12)
    var c = __mlir_op.`pop.array.get`[_type=R, index=Int(0).__mlir_index__()](
        __mlir_op.`pop.array.repeat`[_type=Arr](s)
    )
    c.x = 120
    print(c.x, s.x)
    print("end")
