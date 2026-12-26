# A call's reference result keeps alive what its origin names, not the
# receiver it was called on: a reference into untracked storage, or into
# another value, outlives its receiver, and one declared at the receiver's
# origin keeps it. Untracked storage returns at any declared origin.
from std.memory.alloc import unsafe_alloc


struct Item(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __deinit__(deinit self):
        print("del item", self.n)


struct View[o: ImmOrigin]:
    var p: Pointer[Item, Self.o]

    def __init__(out self, ref[Self.o] item: Item):
        self.p = Pointer(to=item)

    def __deinit__(deinit self):
        print("del view")


struct Cell(Movable):
    var p: Pointer[Int, MutUntrackedOrigin]

    def __init__(out self, n: Int):
        self.p = unsafe_alloc[Int](1)
        self.p.unsafe_write(n)

    def __deinit__(deinit self):
        print("del cell", self.p[])
        self.p.unsafe_free()

    def at(ref self) -> ref[self] Int:
        return self.p[]


def main():
    var item = Item(1)
    var view = View(item)
    print(view.p[].n)
    var cell = Cell(4)
    cell.at() += 1
    print(cell.at())
    print("end")
