# A `read` parameter of a register-passable type whose destructor is trivial
# borrows its argument in a register: the call loads the value before the
# callee runs, so the argument aliases no `mut` one, as at the pin. How the
# type copies does not matter, and the load runs no copy initializer.


struct P(ImplicitlyCopyable, RegisterPassable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __imul__(mut self, rhs: Self):
        self.v = self.v * rhs.v
        self.v += rhs.v

    def into(self, mut other: Self):
        other.v += 1
        other.v += self.v

    def into_field(self, mut n: Int):
        n += 1
        n += self.v


struct Loud(ImplicitlyCopyable, RegisterPassable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v + 100
        print("copy")


struct Once(RegisterPassable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


struct Pinned(Movable where False):
    var p: P

    def __init__(out self, p: P):
        self.p = P(p.v + 1)


def bump(mut a: P, b: P):
    a.v += 1
    a.v += b.v


def risky(mut a: P, b: P) raises:
    a.v += 1
    if b.v > 5:
        raise Error("big " + String(b.v))
    a.v += b.v


def loud(mut a: Loud, b: Loud):
    a.v = 7
    print(a.v, b.v)


def once(mut a: Once, b: Once):
    a.v = 8
    print(a.v, b.v)


def element(mut a: Int, b: Tuple[Int, Int]):
    a = 40
    print(a, b[0], b[1])


def whole(mut a: Tuple[Int, Int], b: Tuple[Int, Int]):
    a[0] = 50
    print(a[0], b[0])


def through(f: def(mut a: P, b: P) thin -> None):
    var x = P(3)
    f(x, x)
    print(x.v)


def pin(p: P) -> Pinned:
    return Pinned(p)


def main() raises:
    var x = P(3)
    x *= x
    print(x.v)
    bump(x, x)
    print(x.v)
    ref r = x
    bump(r, x)
    print(x.v)
    x.into(x)
    print(x.v)
    x.into_field(x.v)
    print(x.v)
    try:
        risky(x, x)
    except e:
        print(e)
    print(x.v)
    through(bump)
    var l = Loud(3)
    loud(l, l)
    var o = Once(4)
    once(o, o)
    var t = (1, 2)
    element(t[0], t)
    whole(t, t)
    var h = Pinned(P(4))
    h = pin(h.p)
    print(h.p.v)
