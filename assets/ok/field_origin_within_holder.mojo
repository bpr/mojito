# A field or tuple element of a holder, at any depth, converts to the
# holder's origin, as the pin's `OriginType::covers` walks field and element
# projections: a nested field returns at `ref[origin_of(self)]` and at
# `ref[origin_of(self.i)]`, a pointer to it is a
# `Pointer[Int, origin_of(self)]`, an annotated local widens a view or a
# pointer over `b.items` to `origin_of(b)`, a tuple field's element returns
# at the holder's origin, and a `mut self` field pointer writes through.
@fieldwise_init
struct In(Copyable, Movable):
    var v: Int


@fieldwise_init
struct Out(Copyable, Movable):
    var i: In

    def deep(ref self) -> ref[origin_of(self)] Int:
        return self.i.v

    def mid(ref self) -> ref[origin_of(self.i)] Int:
        return self.i.v

    def ptr(ref self) -> Pointer[Int, origin_of(self)]:
        return Pointer(to=self.i.v)


struct View[m: Bool, //, o: Origin[mut=m]]:
    var src: Pointer[List[Int], Self.o]

    def __init__(out self, ref[Self.o] src: List[Int]):
        self.src = Pointer(to=src)


struct Box:
    var items: List[Int]

    def __init__(out self):
        self.items = [4]


struct Pair:
    var t: Tuple[Int, Int]

    def __init__(out self):
        self.t = (1, 2)

    def first(ref self) -> ref[origin_of(self)] Int:
        return self.t[0]

    def second(ref self) -> ref[origin_of(self.t)] Int:
        return self.t[1]


struct Cell:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def ptr(mut self) -> Pointer[Int, origin_of(self)]:
        return Pointer(to=self.x)


def main():
    var o = Out(In(5))
    print(o.deep(), o.mid(), o.ptr()[])
    var b = Box()
    var v: View[origin_of(b)] = View(b.items)
    var p: Pointer[List[Int], origin_of(b)] = Pointer(to=b.items)
    print(v.src[][0], p[][0])
    var pair = Pair()
    print(pair.first(), pair.second())
    var cell = Cell(1)
    var q = cell.ptr()
    q[] = 9
    print(cell.x)
