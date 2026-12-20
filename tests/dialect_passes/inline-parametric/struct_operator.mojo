struct V(Copyable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    @always_inline("nodebug")
    def __mul__(self, o: Self) -> Int:
        return self.x * o.x

    @always_inline("nodebug")
    def __neg__(self) -> Int:
        return -self.x

    @always_inline("nodebug")
    def __getitem__(self, i: Int) -> Int:
        return self.x + i


def via_op(a: V, b: V) -> Int:
    return a * b + -a


def via_sub(a: V, i: Int) -> Int:
    return a[i]


def main():
    print(via_op(V(2), V(3)), via_sub(V(3), 4))
