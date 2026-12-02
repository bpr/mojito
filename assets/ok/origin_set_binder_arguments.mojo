# An `OriginSet` binder takes a raw `!lit.origin`, which converts to the set
# of its one origin, or an in-scope `OriginSet` binder, and a call infers it
# from an argument whose type names it.
struct C[os: OriginSet](Movable):
    def __init__(out self):
        pass

    def again(self) -> C[Self.os]:
        return C[Self.os]()

    def hi(self):
        print("C")


struct W[os: OriginSet](Movable):
    var c: C[Self.os]

    def __init__(out self, var c: C[Self.os]):
        self.c = c^


def f[os: OriginSet]():
    print("f")


def g[os: OriginSet]():
    f[os]()
    _ = C[os]()
    print("g")


def show[os: OriginSet](c: C[os]):
    c.hi()


def forward[os: OriginSet](c: C[os]):
    show(c)


def wrap[os: OriginSet](var c: C[os]) -> W[os]:
    return W[os](c^)


def main():
    var x = 1
    var y = 2
    f[origin_of(x)._mlir_origin]()
    g[origin_of(x, y)._mlir_origin]()
    var c = C[origin_of(x)._mlir_origin]()
    show(c)
    forward(c)
    var d = c.again()
    var w = wrap(d^)
    w.c.hi()
    var v = W(C[origin_of(y)._mlir_origin]())
    v.c.hi()
    print(x, y)
