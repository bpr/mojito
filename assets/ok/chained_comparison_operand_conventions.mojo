# Each link of a chained comparison takes its operands as its dunder declares
# them: `var` copies a place, `mut` writes through it, and a conversion is the
# link's own. The first middle is an owned temporary once the first link has
# read it: a place is copied, a temporary stays, and a `^` lends its place.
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

    def __lt__(self, o: Self) -> Bool:
        print("lt", self.v, o.v)
        return self.v < o.v


def a(v: Int) -> A:
    return A(v)


def inc(mut x: Int) -> Int:
    x += 1
    print("inc", x)
    return 10


def set(mut x: A) -> Int:
    x.v += 100
    print("set", x.v)
    return 3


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


def read_links():
    var x = A(1)
    var y = A(2)
    var z = A(3)
    print("-- places")
    print(x < y < z)
    print("-- temps")
    print(a(1) < a(2) < a(3))
    print("-- middle temp")
    print(x < a(2) < z)
    print("-- middle hat")
    print(x < y^ < z)
    y = A(2)
    print("-- three")
    print(x < y < z < a(4))
    print("-- false")
    print(z < a(2) < a(9))
    print("-- rhs mutates")
    print(x < y < A(set(y)))
    var v = 1
    print("-- int")
    print(v < inc(v) < 20)
    print("-- int mid")
    print(0 < v < inc(v))
    print("-- int left")
    print(v < v < inc(v))


def var_links():
    var a_ = L(1)
    var b = L(2)
    var c = L(3)
    print("-- lt le")
    print(a_ < b <= c)
    print("-- le lt")
    print(a_ <= b < c)
    print("-- le le")
    print(a_ <= b <= c)
    print("-- hat")
    print(a_ <= b^)


def main():
    read_links()
    var_links()
