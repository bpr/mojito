# A subscript of a type that declares a `__setitem__` is an lvalue where it is only
# read too. Its receiver and index are evaluated where it is written, and its
# consumer calls the getter once its other operands are evaluated: a call for each
# argument, an operator for both operands, and a store for the value's field. An
# `and` or `or` calls the getter to test the operand and again to take it, and a
# chained comparison calls a middle operand's once for each link. An element of a
# display at a known type has a destination, so its getter runs where it is written.
struct P(ImplicitlyCopyable, Movable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __init__(out self, *, copy: Self):
        self.x = copy.x
        print("copy", self.x)

    def __init__(out self, *, deinit move: Self):
        self.x = move.x
        print("move", self.x)

    def __deinit__(deinit self):
        print("del", self.x)

    def __bool__(self) -> Bool:
        return self.x > 1

    def plus(self, n: Int) -> Int:
        return self.x + n


struct Made(Movable):
    """Makes each element."""

    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, i: Int) -> P:
        print("get", i)
        return P(i)

    def __setitem__(mut self, i: Int, var p: P):
        print("set", i, p.x)
        self.n = p.x


struct Kept(Movable):
    """Lends each element."""

    var a: P
    var b: P

    def __init__(out self):
        self.a = P(1)
        self.b = P(2)

    def __getitem__(ref self, i: Int) -> ref[self.a, self.b] P:
        print("lend", i)
        if i == 1:
            return self.a
        return self.b

    def __setitem__(mut self, i: Int, var p: P):
        print("put", i, p.x)
        self.a = p^


struct Counts(Movable):
    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, i: Int) -> Int:
        print("count", i)
        return i

    def __setitem__(mut self, i: Int, n: Int):
        print("recount", i, n)
        self.n = n


struct Alone(Movable):
    """Declares no setter."""

    var n: Int

    def __init__(out self):
        self.n = 0

    def __getitem__(self, i: Int) -> P:
        print("only", i)
        return P(i)


def idx(i: Int) -> Int:
    print("idx", i)
    return i


def rhs(i: Int) -> Int:
    print("rhs", i)
    return i


def reads(p: P, n: Int):
    print("reads", p.x, n)


def refers(ref p: P, n: Int):
    print("refers", p.x, n)


def takes(var p: P, n: Int):
    print("takes", p.x, n)


def pair(t: Tuple[Int, Int]):
    print("pair", t[0], t[1])


def arguments(made: Made, kept: Kept, alone: Alone):
    reads(made[idx(1)], rhs(2))
    refers(made[idx(1)], rhs(2))
    takes(made[idx(1)], rhs(2))
    reads(kept[idx(1)], rhs(2))
    reads(alone[idx(1)], rhs(2))
    print(made[idx(3)].plus(rhs(4)))


def operators(made: Made, counts: Counts):
    print(counts[idx(1)] + rhs(2))
    var either = made[idx(1)] or made[idx(2)]
    print(either.x)
    var both = made[idx(1)] and made[idx(2)]
    print(both.x)
    print(counts[idx(1)] < counts[idx(2)] < rhs(3))
    print(made[idx(5)].x if counts[idx(1)] == 1 else 0)


def stores(mut made: Made, mut kept: Kept, mut counts: Counts):
    made[counts[idx(1)]] = made[idx(2)]
    kept[idx(1)].x = made[idx(4)].x
    counts[idx(1)] += counts[idx(2)]
    counts[counts[idx(3)]] += rhs(1)


def displays(counts: Counts):
    var inferred = (counts[idx(1)], counts[idx(2)])
    var annotated: Tuple[Int, Int] = (counts[idx(1)], counts[idx(2)])
    print(inferred[0], annotated[1])
    pair((counts[idx(1)], counts[idx(2)]))
    var a = 0
    var b = 0
    a, b = counts[idx(3)], counts[idx(4)]
    print(a, b)
    a, _ = counts[idx(5)], counts[idx(6)]
    print(a)
    print(t"{counts[idx(7)]} {rhs(8)}")


def main() raises:
    var made = Made()
    var kept = Kept()
    var counts = Counts()
    arguments(made, kept, Alone())
    operators(made, counts)
    stores(made, kept, counts)
    displays(counts)
    print("end")
