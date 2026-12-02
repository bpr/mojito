# A declared `ref[o]` argument has one origin, `o`: `origin_of(self)` and
# `origin_of(x)` name it in the signature as in the body, whole and as a
# pointer's origin, so a body cast to `origin_of(self)` returns at the
# declared result. A trait requirement spelling the same signature binds
# the same binder, and a sibling call's view result converts to it.
struct W:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def ptr[m: Bool, //, o: Origin[mut=m]](
        ref[o] self,
    ) -> Pointer[Int, origin_of(self)]:
        return Pointer(to=self.x).unsafe_origin_cast[origin_of(self)]()

    def whole[m: Bool, //, o: Origin[mut=m]](
        ref[o] self,
    ) -> Pointer[W, origin_of(self)]:
        return Pointer(to=self)

    def other[m: Bool, //, o: Origin[mut=m]](
        self, ref[o] w: W
    ) -> Pointer[Int, origin_of(w)]:
        return Pointer(to=w.x).unsafe_origin_cast[origin_of(w)]()


def field_of[m: Bool, //, o: Origin[mut=m]](
    ref[o] w: W,
) -> Pointer[Int, origin_of(w)]:
    return Pointer(to=w.x).unsafe_origin_cast[origin_of(w)]()


trait HasPtr:
    def ptr[m: Bool, //, o: Origin[mut=m]](
        ref[o] self,
    ) -> Pointer[Int, origin_of(self)]:
        ...


struct Cell[n: Int](HasPtr):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x + Self.n

    def ptr[m: Bool, //, o: Origin[mut=m]](
        ref[o] self,
    ) -> Pointer[Int, origin_of(self)]:
        return Pointer(to=self.x).unsafe_origin_cast[origin_of(self)]()


def read[T: HasPtr](ref t: T) -> Int:
    return t.ptr()[]


def bump[T: HasPtr](mut t: T):
    t.ptr()[] += 1


@fieldwise_init
struct EntryView[m: Bool, //, T: ImplicitlyCopyable & Deinitable, o: Origin[mut=m]](
    ImplicitlyCopyable
):
    var src: Pointer[List[Self.T], Self.o]
    var index: Int

    def size(self) -> Int:
        return len(self.src[]) - self.index


struct Shelf[T: ImplicitlyCopyable & Deinitable]:
    var items: List[Self.T]

    def __init__(out self):
        self.items = List[Self.T]()

    def add(mut self, var value: Self.T):
        self.items.append(value^)

    def entries[ms: Bool, //, os: Origin[mut=ms]](
        ref[os] self,
    ) -> EntryView[Self.T, origin_of(self)]:
        return EntryView[Self.T](
            Pointer(to=self.items).unsafe_origin_cast[origin_of(self)](), 0
        )

    def view(ref self) -> EntryView[Self.T, origin_of(self)]:
        return self.entries()


def main():
    var w = W(3)
    print(w.ptr()[], w.whole()[].x)
    w.ptr()[] = 4
    var v = W(5)
    print(w.x, v.other(w)[], field_of(v)[])
    var c = Cell[1](3)
    print(read(c))
    bump(c)
    c.ptr()[] += 1
    print(c.x)
    var shelf = Shelf[Int]()
    shelf.add(4)
    shelf.add(5)
    print(shelf.view().size(), shelf.entries().size())
