# A pointer handed to a struct's constructor, read through the struct after the
# pointee's last direct use. The struct's type names `xs`, which keeps it
# alive.
struct Cell[T: Copyable & Deinitable](Movable):
    var item: Self.T

    def __init__(out self, var first: Self.T):
        self.item = first^

    def get(self) -> Self.T:
        return self.item.copy()


def main():
    var xs: List[Int] = [1, 2, 3]
    var p: Pointer[List[Int], ImmOrigin(origin_of(xs))] = Pointer(to=xs)
    var c = Cell[Pointer[List[Int], ImmOrigin(origin_of(xs))]](p)
    print(c.item[][1])
    print(c.get()[][1])
    var q = c.get()
    print(q[][1])
    print(len(c.item[]))
