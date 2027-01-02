# A receiver reached through a field, an element, a pointer, a walrus, or a
# reference is read with its call's arguments, once they are evaluated.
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

    def mt(mut self, k: Int) -> Int:
        self.v += k
        print("mt", self.v, k)
        return self.v

    def ow(var self, k: Int) -> Int:
        print("ow", self.v, k)
        return self.v

    def __add__(self, o: Self) -> Self:
        print("add", self.v, o.v)
        return Self(self.v + o.v)

    def __lt__(self, o: Self) -> Bool:
        print("lt", self.v, o.v)
        return self.v < o.v

    def __contains__(self, o: Int) -> Bool:
        print("contains", self.v, o)
        return self.v == o


def n(v: Int) -> Int:
    print("n", v)
    return v


def a(v: Int) -> A:
    return A(v)


def set(mut x: A) -> Int:
    x.v += 100
    print("set", x.v)
    return 3


struct H(Copyable, Movable):
    var f: A
    var k: Int

    def __init__(out self, v: Int):
        self.f = A(v)
        self.k = v

    def get(ref self) -> ref[self.f] A:
        print("get")
        return self.f


def h(v: Int) -> H:
    print("h", v)
    return H(v)


def bad(v: Int) raises -> Int:
    print("bad")
    raise Error("bad")


struct R(TrivialRegisterPassable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def rd(self, k: Int) -> Int:
        return self.v + k

    def mt(mut self, k: Int) -> Int:
        self.v += k
        return self.v

    def ow(var self, k: Int) -> Int:
        return self.v + k


def bump(mut r: R) -> Int:
    r.v += 100
    return 1


def thr() raises:
    try:
        _ = a(1).rd(bad(1))
    except:
        print("caught")
    try:
        _ = a(2).ow(bad(1))
    except:
        print("caught")
    try:
        _ = (a(3) + A(bad(1))).v
    except:
        print("caught")
    try:
        print(a(4) < a(5) < A(bad(1)))
    except:
        print("caught")
    try:
        print(bad(1) in a(6))
    except:
        print("caught")
    try:
        _ = (a(7) if n(1) > 0 else a(8)).rd(bad(1))
    except:
        print("caught")


def reg():
    var r = R(1)
    print("-- reg read")
    print(r.rd(bump(r)))
    print("-- reg var")
    print(r.ow(bump(r)))
    print("-- reg mut")
    print(r.mt(bump(r)))
    ref q = r
    print("-- reg ref read")
    print(q.rd(bump(r)))
    print("-- reg ref var")
    print(q.ow(bump(r)))
    print("-- reg walrus")
    print((r := R(3)).rd(bump(r)))
    print("-- reg hat")
    print(r^.ow(n(2)))


def main() raises:
    var x = A(1)
    print("-- tempfield read")
    _ = h(5).f.rd(n(2))
    print("-- tempfield var")
    _ = h(5).f.ow(n(2))
    print("-- get field")
    print(h(6).get().v)
    print("-- get on temp")
    _ = h(6).get().rd(n(2))
    print("-- ref var")
    ref r = x
    _ = r.ow(set(x))
    print("-- ref read")
    _ = r.rd(set(x))
    print("-- walrus")
    _ = (x := a(4)).rd(n(3))
    print("-- walrus var")
    _ = (x := a(4)).ow(n(3))
    var l = [A(1), A(2)]
    print("-- item read")
    _ = l[n(0)].rd(n(3))
    print("-- item var")
    _ = l[n(0)].ow(n(3))
    print("-- item var mutated")
    _ = l[n(0)].ow(set(l[0]))
    print("-- item mut")
    _ = l[n(1)].mt(n(3))
    print("-- item field")
    print(l[n(1)].v + n(3))
    var t = (A(3), 4)
    print("-- tuple read")
    _ = t[0].rd(n(3))
    print("-- tuple var")
    _ = t[0].ow(set(t[0]))
    print("-- ptr")
    var p = Pointer(to=x)
    _ = p[].rd(n(3))
    _ = p[].ow(set(x))
    print("-- str")
    print("abc".byte_length() + n(1))
    print("-- raise"); thr()
    reg()
