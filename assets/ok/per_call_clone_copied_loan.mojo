# A method with a parameter of its own stores a copy of its argument.
# `value.copy()` names no argument expression, so what keeps `xs` alive is the
# type of `s`, which names it.
struct Slot[T: Copyable & Deinitable](Movable):
    var items: List[Self.T]

    def __init__(out self):
        self.items = List[Self.T]()

    def put[U: Copyable & Deinitable](mut self, value: Self.T, tag: U) -> U:
        self.items.append(value.copy())
        return tag.copy()


def main():
    var xs: List[Int] = [7, 8, 9]
    var s = Slot[Pointer[List[Int], ImmOrigin(origin_of(xs))]]()
    var p: Pointer[List[Int], ImmOrigin(origin_of(xs))] = Pointer(to=xs)
    var t = s.put(p, 3)
    print(t, len(s.items), s.items[0][][1])
