struct V(Copyable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    @always_inline("nodebug")
    def __add__(self, o: Self) -> Int:
        return self.x + o.x

    @always_inline("nodebug")
    def __getitem__(self, i: Int, j: Int) -> Int:
        return self.x * i + j


def via_op(a: V, b: V) -> Int:
    return a + b


def via_sub(a: V, i: Int) -> Int:
    return a[i, 2]


def main():
    print(via_op(V(1), V(2)), via_sub(V(3), 4))
