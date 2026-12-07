# A comparison whose left operand has no method taking the right one tries
# the right operand's mirrored method, as upstream's `emitBinOpCall`
# reflects it since `d3e6f18fd2`: `0 < r` is `r.__gt__(0)`, `0 == r` is
# `r.__eq__(0)`. Both operands still evaluate left to right, a chain's
# reflected link included; a reflected link lends either operand its
# dunder takes `mut`; and a literal left operand converts to the
# right operand's parameter (`3 < UInt(4)`, `0 < x` over a `Float64`).
struct R(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __lt__(self, other: Int) -> Bool:
        return self.v < other

    def __le__(self, other: Int) -> Bool:
        return self.v <= other

    def __gt__(self, other: Int) -> Bool:
        return self.v > other

    def __ge__(self, other: Int) -> Bool:
        return self.v >= other

    def __eq__(self, other: Int) -> Bool:
        return self.v == other

    def __ne__(self, other: Int) -> Bool:
        return self.v != other


struct Big(Movable):
    var name: String
    var v: Int

    def __init__(out self, name: String, v: Int):
        self.name = name
        self.v = v

    def __gt__(self, other: Int) -> Bool:
        print("Big.__gt__", self.name, other)
        return self.v > other

    def __lt__(self, other: Int) -> Bool:
        print("Big.__lt__", self.name, other)
        return self.v < other


struct Ticker(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __gt__(mut self, other: Int) -> Bool:
        self.v += 1
        return self.v > other

    def __lt__(self, other: Int) -> Bool:
        return self.v < other


struct Counter(ImplicitlyCopyable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __gt__(self, other: Int) -> Bool:
        return self.n > other


struct Bumper(ImplicitlyCopyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __gt__(self, mut other: Counter) -> Bool:
        other.n += 1
        return self.v > other.n


trait AboveInt:
    def __gt__(self, other: Int) -> Bool:
        ...


@fieldwise_init
struct Above(AboveInt, ImplicitlyCopyable):
    var v: Int

    def __gt__(self, other: Int) -> Bool:
        return self.v > other


def above_zero[T: AboveInt](t: T) -> Bool:
    return 0 < t


def above_chain[T: AboveInt](t: T, k: Int) -> Bool:
    return k < 1 < t


def side(n: Int) -> Int:
    print("side", n)
    return n


def make(name: String, v: Int) -> Big:
    print("make", name)
    return Big(name, v)


def main():
    var r = R(5)
    print(0 < r, 0 <= r, 0 > r, 0 >= r, 5 == r, 5 != r)
    print(0 < r < 100, 10 < r < 100, 0 < r <= 5)
    var n = 3
    print(n < r, n > r)
    var b = Big("b", 7)
    print(side(1) < b)
    print(side(1) < make("t", 4) < side(9))
    print(side(10) < make("u", 4) < side(9))
    print(0 < b, b > 0)
    var x: Float64 = 1.5
    print(0 < x, 0 < x < 100, 2 >= x)
    print(3 < UInt(4), 3 == UInt(3), 5 <= UInt(4), 5 != UInt(4))
    # A reflected link lends its right operand as a `mut self` receiver,
    # and its left one as a `mut` argument.
    var t = Ticker(3)
    print(0 < t < 10, t.v)
    print(n < 2 < t, t.v)
    var c = Counter(1)
    var bumper = Bumper(5)
    print(c < bumper, c.n)
    var lo = 0
    print(lo < 1 < c < bumper, c.n)
    # Through a bound's requirement.
    print(above_zero(Above(3)), above_zero(Above(-1)))
    print(above_chain(Above(3), 0), above_chain(Above(3), 2), above_chain(Above(0), 0))
