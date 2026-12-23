# A walrus stores where it is written. A register-passable one is the value
# stored; a memory one is its destination, read at the call's setup, after the
# later operands.
struct R(TrivialRegisterPassable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x


def bump(mut v: Int) -> Int:
    v += 100
    return v


def bumpr(mut v: R) -> Int:
    v.x += 100
    return v.x


def two(a: Int, b: Int):
    print("two", a, b)


def owned(var a: Int, b: Int):
    print("owned", a, b)


struct C(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy", self.v)


def bumpc(mut c: C) -> Int:
    c.v += 100
    return c.v


def take(var a: C, b: Int):
    print("own", a.v, b)


def lend(a: C, b: Int):
    print("lend", a.v, b)


def fields(a: Int, b: Int):
    print("field", a, b)


def main():
    var n = 0
    two((n := 5), bump(n))
    two(n, bump(n))
    owned((n := 5), bump(n))
    owned(n, bump(n))
    var r = R(1)
    two((r := R(4)).x, bumpr(r))
    two(r.x, bumpr(r))
    var xs = [1, 2]
    two((xs[0] := 9), bump(xs[0]))
    two(xs[0], bump(xs[0]))
    print((n := 3) + bump(n))
    print(n + bump(n))
    var c = C(1)
    lend((c := C(4)), bumpc(c))
    take((c := C(5)), bumpc(c))
    take(c, bumpc(c))
    fields((c := C(6)).v, bumpc(c))
    print((c := C(7)).v + bumpc(c))
    n = 0
    while (n := n + 1) < 3:
        print(n)
