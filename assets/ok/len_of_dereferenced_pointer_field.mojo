# `len` of a list reached through a pointer held in a struct field. The
# struct's type names `xs`, which keeps it alive.
struct Cell[T: Copyable & Deinitable](Movable):
    var item: Self.T

    def __init__(out self, var first: Self.T):
        self.item = first^

    def put(mut self, var value: Self.T):
        self.item = value^


def main():
    var xs: List[Int] = [1, 2, 3]
    var p: Pointer[List[Int], ImmOrigin(origin_of(xs))] = Pointer(to=xs)
    var c = Cell[Pointer[List[Int], ImmOrigin(origin_of(xs))]](p)
    c.put(p)
    print(len(c.item[]))
