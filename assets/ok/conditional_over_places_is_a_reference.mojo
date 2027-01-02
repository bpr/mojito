# A conditional expression over two places is a reference, which its consumer
# reads in place. One with an arm a `ref` binding or a reference-bound loop
# target names copies that arm instead.
struct A(Copyable, ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v
        print("A", v)

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy A", self.v)

    def __init__(out self, *, deinit move: Self):
        self.v = move.v
        print("move A", self.v)

    def __deinit__(deinit self):
        print("end A", self.v)

    def rd(self, k: Int) -> Int:
        print("rd", self.v, k)
        return self.v

    def ow(var self, k: Int) -> Int:
        print("ow", self.v, k)
        return self.v

    def __add__(self, o: Self) -> Self:
        print("add", self.v, o.v)
        return Self(self.v + o.v)

    def __bool__(self) -> Bool:
        print("bool", self.v)
        return self.v != 0


def n(v: Int) -> Int:
    print("n", v)
    return v


def a(v: Int) -> A:
    return A(v)


def cc[b: Bool](p: A, q: A):
    _ = (p if b else q).rd(n(4))
    _ = (p if b else A(77)).rd(n(4))
    print(((p if b else q) + p).v)


def bound_arms():
    var x = A(3)
    var y = A(4)
    ref r = x
    ref q = y
    print("-- x r")
    _ = (x if n(1) > 0 else r).rd(n(4))
    print("-- r q")
    _ = (r if n(1) > 0 else q).rd(n(4))
    print("-- x y if")
    if x if n(1) > 0 else y:
        print("yes")
    print("-- r q and")
    print(((r if n(1) > 0 else q) and y).v)
    print("-- add")
    print(((r if n(1) > 0 else q) + y).v)


def element_arms():
    var l = [A(1), A(2)]
    var x = A(3)
    ref r = x
    print("-- items")
    _ = (l[n(0)] if n(1) > 0 else l[n(1)]).rd(n(4))
    print("-- ref place")
    _ = (r if n(1) > 0 else l[1]).rd(n(4))
    print("-- items var")
    _ = (l[n(0)] if n(1) > 0 else l[n(1)]).ow(n(4))
    print("-- item temp")
    _ = (l[n(0)] if n(1) > 0 else a(9)).ow(n(4))
    print("-- bool if")
    if x if n(1) > 0 else r:
        print("yes")
    print("-- index")
    var q = [l[0], x]
    print((l if n(1) > 0 else q)[n(0)].v)
    print("-- len")
    print(len(l if n(1) > 0 else q))
    print("-- comptime"); cc[True](x, l[0]); cc[False](x, l[0])


def loop_arms():
    var x = A(3)
    var xs = List[A]()
    xs.append(A(11))
    for ref k in xs:
        print("- for ref")
        _ = (k if n(1) > 0 else x).rd(n(4))
    for k in xs:
        print("- for")
        _ = (k if n(1) > 0 else x).rd(n(4))
    for var k in xs:
        print("- for var")
        _ = (k if n(1) > 0 else x).rd(n(4))
    print(xs[0].v, x.v)


def main():
    bound_arms()
    element_arms()
    loop_arms()
