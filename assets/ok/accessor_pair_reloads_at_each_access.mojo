# A subscript its `__getitem__` loads and its `__setitem__` stores is loaded at
# each access: an augmented store of a field loads the element to read the field
# and again to write it, each after the right-hand side. A call loads one given to
# a `mut` parameter with its other arguments and stores it once it returns, the
# last loaded first, and stores nothing when it raises. A walrus keeps the value
# it stored.
struct P(ImplicitlyCopyable, Movable):
    var x: Int
    var y: Int

    def __init__(out self, x: Int, y: Int):
        self.x = x
        self.y = y

    def __init__(out self, *, copy: Self):
        self.x = copy.x
        self.y = copy.y
        print("copy", self.x, self.y)

    def __deinit__(deinit self):
        print("del", self.x, self.y)

    def bump(mut self, n: Int) -> Int:
        self.x += n
        print("bump", self.x)
        return self.x

    def both(mut self, mut other: Int, n: Int) raises:
        self.x += n
        other += n
        print("both", self.x, other)
        if n == 9:
            raise Error("nine")


struct Inner(ImplicitlyCopyable, Movable):
    var p: P

    def __init__(out self):
        self.p = P(1, 10)

    def __init__(out self, *, copy: Self):
        self.p = copy.p
        print("copy inner")

    def __getitem__(self, i: Int) -> P:
        print("inner get", i)
        return self.p

    def __setitem__(mut self, i: Int, p: P):
        print("inner set", i, p.x, p.y)
        self.p = p


struct Outer(Movable):
    var inner: Inner

    def __init__(out self):
        self.inner = Inner()

    def __getitem__(self, i: Int) -> Inner:
        print("outer get", i)
        return self.inner

    def __setitem__(mut self, i: Int, inner: Inner):
        print("outer set", i, inner.p.x, inner.p.y)
        self.inner = inner


struct Counts(Movable):
    var held: List[Int]
    var reads: Int

    def __init__(out self):
        self.held = [1, 2, 3]
        self.reads = 0

    def __getitem__(mut self, i: Int) -> Int:
        self.reads += 1
        print("read", i)
        return self.held[i]

    def __setitem__(mut self, i: Int, n: Int):
        print("write", i, n)
        self.held[i] = n


def idx(i: Int) -> Int:
    print("idx", i)
    return i


def rhs(i: Int) -> Int:
    print("rhs", i)
    return i


def two(mut a: Int, mut b: Int) -> Int:
    a += 1
    b += 2
    print("two", a, b)
    return a + b


def main() raises:
    var inner = Inner()
    var outer = Outer()
    var counts = Counts()
    print("-- augmented field")
    inner[idx(0)].x += rhs(4)
    print("-- augmented field of a nested pair")
    outer[idx(1)][idx(2)].y += rhs(5)
    print("-- receiver")
    print(inner[idx(0)].bump(rhs(6)))
    print("-- two arguments")
    print(two(counts[idx(0)], counts[idx(1)]))
    print("-- receiver and argument")
    inner[0].both(counts[2], 3)
    print("-- raise")
    try:
        inner[0].both(counts[2], 9)
    except e:
        print("caught", e)
    print("-- walrus")
    print((inner[idx(0)] := P(7, 8)).x)
    print("-- walrus of a field")
    print((inner[idx(0)].y := rhs(9)) + 1)
    print("-- loop")
    while counts[0] < 4:
        counts[0] += 1
    print("end", inner.p.x, inner.p.y, outer.inner.p.x, outer.inner.p.y)
    print(counts.held[0], counts.held[1], counts.held[2], counts.reads)
