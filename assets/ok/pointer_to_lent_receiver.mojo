# A lent receiver (`self`, `mut self`, or a bare `ref self`) has one
# origin, which `origin_of(self)` names in the signature and the body
# alike: `Pointer(to=self)`, a `ref[o]` call over `self`, and a method
# result over `self` are all at `origin_of(self)`.


def pointer_of[o: Origin](ref[o] x: Cell) -> Pointer[Cell, o]:
    return Pointer(to=x)


struct Cell(Movable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def read_at(self) -> Pointer[Cell, origin_of(self)]:
        return Pointer(to=self)

    def mut_at(mut self) -> Pointer[Cell, origin_of(self)]:
        return Pointer(to=self)

    def ref_at(ref self) -> Pointer[Cell, origin_of(self)]:
        return Pointer(to=self)

    def read_bytes(self) -> Pointer[UInt8, origin_of(self)]:
        return Pointer(to=self).unsafe_bitcast[UInt8]()

    def mut_bytes(mut self) -> Pointer[UInt8, origin_of(self)]:
        return Pointer(to=self).unsafe_bitcast[UInt8]()

    def ref_bytes(ref self) -> Pointer[UInt8, origin_of(self)]:
        return Pointer(to=self).unsafe_bitcast[UInt8]()

    def read_through_call(self) -> Pointer[Cell, origin_of(self)]:
        return pointer_of(self)

    def mut_through_call(mut self) -> Pointer[Cell, origin_of(self)]:
        return pointer_of(self)

    def read_through_method(self) -> Pointer[Cell, origin_of(self)]:
        return self.read_at()

    def mut_through_method(mut self) -> Pointer[Cell, origin_of(self)]:
        return self.mut_at()

    def frozen(mut self) -> Pointer[Cell, ImmOrigin(origin_of(self))]:
        return Pointer(to=self).as_imm()

    def bump_twice(mut self) -> Int:
        var p = Pointer(to=self)
        p[].x += 1
        var q: Pointer[Cell, origin_of(self)] = Pointer(to=self)
        q[].x += 1
        return self.x

    def mutable_from_mut(mut self) -> Bool:
        return Pointer(to=self).mut

    def mutable_from_read(self) -> Bool:
        return Pointer(to=self).mut


def main():
    var c = Cell(7)
    print(c.read_at()[].x, c.mut_at()[].x, c.ref_at()[].x)
    print(Int(c.read_bytes()[]), Int(c.mut_bytes()[]), Int(c.ref_bytes()[]))
    print(c.read_through_call()[].x, c.mut_through_call()[].x)
    print(c.read_through_method()[].x, c.mut_through_method()[].x)
    print(c.frozen()[].x)
    print(c.bump_twice())
    print(c.mutable_from_mut(), c.mutable_from_read())
    var p = c.mut_at()
    p[].x = 1
    print(c.x)
    var s = String("hi")
    print(Int(s.unsafe_ptr()[]), Int(s.unsafe_ptr()[unsafe_offset=1]))
