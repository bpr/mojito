# A `pop.array` op over a register-passable element whose copy and
# destruction run code copies the element's bits, running no copy
# initializer, and a `!pop.array` never destroys its elements: only the
# operand temporaries and the values `get` reads out are destroyed. A struct
# holding one is trivially copyable, movable, and destructible.
from std.traits import IsTriviallyCopyable, IsTriviallyDeinitable, IsTriviallyMovable


struct R(ImplicitlyCopyable, RegisterPassable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __init__(out self, *, copy: Self):
        print("copy", copy.x)
        self.x = copy.x + 100

    def __deinit__(deinit self):
        print("del", self.x)


comptime Arr = __mlir_type[`!pop.array<2, `, R, `>`]


struct B(ImplicitlyCopyable, RegisterPassable):
    var v: Arr

    def __init__(out self, x: Int):
        self.v = __mlir_op.`pop.array.repeat`[_type=Arr](R(x))

    def first(self) -> R:
        return __mlir_op.`pop.array.get`[
            _type=R, index=Int(0).__mlir_index__()
        ](self.v)


struct A[T: ImplicitlyCopyable & Deinitable & RegisterPassable, n: Int]:
    var v: __mlir_type[`!pop.array<`, Self.n.__mlir_index__(), `, `, Self.T, `>`]

    def __init__(out self, fill: Self.T):
        self.v = __mlir_op.`pop.array.repeat`[
            _type=__mlir_type[
                `!pop.array<`, Self.n.__mlir_index__(), `, `, Self.T, `>`
            ]
        ](fill)

    def get[i: Int](self) -> Self.T:
        return __mlir_op.`pop.array.get`[_type=Self.T, index=i.__mlir_index__()](
            self.v
        )


def main():
    var arr = __mlir_op.`pop.array.repeat`[_type=Arr](R(7))
    print("built")
    var b = __mlir_op.`pop.array.get`[_type=R, index=Int(1).__mlir_index__()](arr)
    print("got", b.x)
    var arr2 = __mlir_op.`pop.array.replace`[
        _type=Arr, index=Int(0).__mlir_index__()
    ](R(9), arr)
    print("replaced")
    var c = __mlir_op.`pop.array.get`[_type=R, index=Int(0).__mlir_index__()](arr2)
    print("got", c.x)
    var e = arr2
    print("copied")
    var f = __mlir_op.`pop.array.get`[_type=R, index=Int(1).__mlir_index__()](e)
    print("got", f.x)

    comptime assert IsTriviallyCopyable[B]
    comptime assert IsTriviallyDeinitable[B]
    comptime assert IsTriviallyMovable[B]
    var s = B(1)
    var t = s
    print(t.first().x)
    print(s.first().x)

    var g = A[R, 2](R(3))
    print(g.get[1]().x)
    var h = g^
    print(h.get[0]().x)
    print("end")
