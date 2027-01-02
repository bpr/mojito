# A link of a chained comparison lends a `mut` parameter the operand's place,
# and converts an operand for its own dunder alone, on either side.
struct M(Copyable, ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy M", self.v)

    def __deinit__(deinit self):
        print("end M", self.v)

    def __lt__(self, mut o: Self) -> Bool:
        o.v += 10
        print("lt mut", self.v, o.v)
        return self.v < o.v

    def __gt__(mut self, o: Self) -> Bool:
        self.v += 10
        print("gt mut", self.v, o.v)
        return self.v > o.v

    def __le__(self, o: Self) -> Bool:
        print("le", self.v, o.v)
        return self.v <= o.v


struct A(Copyable, ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v
        print("A", v)

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy A", self.v)

    def __deinit__(deinit self):
        print("end A", self.v)


struct W(Copyable, ImplicitlyCopyable, Movable):
    var v: Int

    @implicit
    def __init__(out self, a: A):
        self.v = a.v
        print("W from", a.v)

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy W", self.v)

    def __deinit__(deinit self):
        print("end W", self.v)

    def __lt__(self, o: Self) -> Bool:
        print("W lt", self.v, o.v)
        return self.v < o.v

    def __le__(self, var o: Self) -> Bool:
        print("W le", self.v, o.v)
        return self.v <= o.v

    def __gt__(self, o: A) -> Bool:
        print("W gt A", self.v, o.v)
        return self.v > o.v

    def __rgt__(self, o: A) -> Bool:
        print("W rgt A", self.v, o.v)
        return o.v > self.v


struct R(Copyable, ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy R", self.v)

    def __deinit__(deinit self):
        print("end R", self.v)

    def __gt__(self, o: Int) -> Bool:
        print("gt", self.v, o)
        return self.v > o

    def __lt__(self, o: Int) -> Bool:
        print("lt", self.v, o)
        return self.v < o


def lent() raises:
    var a = M(1)
    var b = M(2)
    var c = M(30)
    print("-- mut arg")
    print(a < b <= c)
    print(b.v)
    print("-- mut arg third")
    print(a <= b < c)
    print(c.v)
    print("-- mut arg third mid")
    print(a <= M(1) < c <= M(90))
    print(c.v)
    print("-- mut recv first")
    print(a > b <= c)
    print(a.v)
    print("-- mut recv third")
    print(a <= M(50) <= c > b)
    print(c.v)


def converted() raises:
    var x = A(5)
    var u = W(1)
    print("-- conv mid")
    print(u < x < W(9))
    print("-- conv mid temp")
    print(u < A(6) < W(7))
    print("-- conv var mid")
    print(u <= x < W(9))
    print("-- conv var mid2")
    print(u <= x)
    var r = R(4)
    print("-- refl")
    print(1 < r < 9)
    print("-- refl temp")
    print(1 < R(6) < 9)
    print("-- refl last")
    print(1 < 2 < r)
    print("-- refl int")
    print(r > 2 < r)
    var f: Float64 = 2.5
    print("-- float mid")
    print(1 < f < 3)


def main() raises:
    lent()
    converted()
