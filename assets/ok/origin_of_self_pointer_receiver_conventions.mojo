# A pointer over `origin_of(self)` takes the mutability the receiver's
# convention gives: a `mut self` method's is writable, a read `self`
# method's read-only, and a bare `ref self` method's the receiver's. A struct
# whose own origin binder sits first reads the receiver's convention, never
# that binder's `mut`.
struct Holder[mut: Bool, //, o: Origin[mut=mut]]:
    var x: Int
    var q: Pointer[Int, Self.o]

    def __init__(out self, x: Int, q: Pointer[Int, Self.o]):
        self.x = x
        self.q = q

    def ptr(mut self) -> Pointer[Int, origin_of(self)]:
        return Pointer(to=self.x).unsafe_origin_cast[origin_of(self)]()

    def rptr(ref self) -> Pointer[Int, origin_of(self)]:
        return Pointer(to=self.x).unsafe_origin_cast[origin_of(self)]()

    def iptr(self) -> Pointer[Int, origin_of(self)]:
        return Pointer(to=self.x).unsafe_origin_cast[origin_of(self)]()


struct Plain:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def iptr(self) -> Pointer[Int, origin_of(self)]:
        return Pointer(to=self.x).unsafe_origin_cast[origin_of(self)]()

    def mptr(mut self) -> Pointer[Int, origin_of(self)]:
        return Pointer(to=self.x).unsafe_origin_cast[origin_of(self)]()

    def rptr(ref self) -> Pointer[Int, origin_of(self)]:
        return Pointer(to=self.x).unsafe_origin_cast[origin_of(self)]()


def main():
    var y = 3
    var h = Holder(1, Pointer(to=y).as_imm())
    var p = h.ptr()
    p[] = 7
    print(h.x)
    var r = h.rptr()
    r[] = 8
    print(h.x)
    print(h.iptr()[])

    var g = Plain(1)
    print(g.iptr()[])
    var m = g.mptr()
    m[] = 5
    var s = g.rptr()
    s[] = 6
    print(g.x)
    var c = Plain(2)
    print(c.rptr()[])
