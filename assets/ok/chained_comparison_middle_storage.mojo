# A chained comparison holds each middle operand where its value lies: a
# field, an element, what a reference refers to, a field of a temporary, a
# conditional expression, or a temporary in storage of its own.
struct L(Copyable, ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy L", self.v)

    def __init__(out self, *, deinit move: Self):
        self.v = move.v
        print("move L", self.v)

    def __deinit__(deinit self):
        print("end L", self.v)

    def __lt__(self, o: Self) -> Bool:
        print("lt", self.v, o.v)
        return self.v < o.v

    def __le__(self, var o: Self) -> Bool:
        print("le", self.v, o.v)
        return self.v <= o.v


struct H(Movable):
    var f: L
    var g: Int

    def __init__(out self, v: Int):
        self.f = L(v)
        self.g = v


def rf(ref h: H) -> ref[h.f] L:
    return h.f


def mk(v: Int) -> H:
    return H(v)


def bump(mut h: H) -> Int:
    h.f.v += 10
    h.g += 10
    print("bump", h.f.v)
    return 1


def l(v: Int) -> L:
    return L(v)


def places() raises:
    var h = H(2)
    var a_ = L(1)
    var xs = [L(1), L(2), L(3)]
    var ns = [1, 2, 3]
    print("-- field")
    print(a_ < h.f < L(5))
    print("-- field int")
    print(0 < h.g < 5)
    print("-- field int bump")
    print(0 < h.g < bump(h))
    print("-- field third bump")
    print(a_ < L(3) < h.f < L(bump(h)))
    print("-- elem")
    print(xs[0] < xs[1] < xs[2])
    print("-- elem int")
    print(ns[0] < ns[1] < ns[2])
    print("-- ref")
    print(a_ < rf(h) < L(50))
    print("-- ref third")
    print(a_ < L(3) < rf(h) < L(50))
    print("-- temp field")
    print(a_ < mk(4).f < L(5))
    print("-- temp field int")
    print(0 < mk(4).g < 5)
    ref r = h.f
    print("-- ref bind")
    print(a_ < r < L(50))
    print("-- cond")
    print(a_ < (L(3) if h.g > 0 else L(4)) < L(50))
    print("-- cond pl")
    print(a_ < (xs[1] if h.g > 0 else xs[2]) < L(50))


def temporaries() raises:
    var a_ = L(1)
    var c = L(3)
    print("-- second var temp")
    print(a_ < l(2) <= c)
    print("-- third place")
    print(a_ < l(2) <= c < l(5))
    print("-- third place var")
    print(a_ < l(2) < c <= l(5))


def transfers() raises:
    var a_ = L(1)
    var b = L(2)
    var c = L(3)
    print("-- hat var second")
    print(a_ < b^ <= c)
    b = L(2)
    print("-- hat last")
    print(a_ < b < c^)
    c = L(3)
    print("-- hat third")
    print(a_ < b < c^ < L(9))
    print("-- hat first")
    print(a_^ < b < L(9))


def main() raises:
    places()
    temporaries()
    transfers()
