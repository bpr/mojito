# A raising `@implicit` initializer and a raising `__iter__` store their error
# into the `try`'s slot of its type as any call does, and the handler converts
# it there, as upstream's `finalizeErrorSlots` does for every raise of the body.
struct AErr(Movable, Writable):
    def __init__(out self, code: Int):
        print("new A", code)

    def __init__(out self, *, deinit move: Self):
        pass

    def __deinit__(deinit self):
        print("~AErr")

    def write_to(self, mut w: Some[Writer]):
        w.write("AErr")


struct BErr(Movable, Writable):
    def __init__(out self, msg: String):
        print("new B", msg)

    @implicit
    def __init__(out self, a: AErr):
        print("conv", a)

    def __init__(out self, *, deinit move: Self):
        pass

    def __deinit__(deinit self):
        print("~BErr")

    def write_to(self, mut w: Some[Writer]):
        w.write("BErr")


struct N(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __init__(out self, *, deinit move: Self):
        self.n = move.n

    def __deinit__(deinit self):
        print("~N", self.n)


def fa(n: N, c: Bool) raises AErr:
    if c:
        raise AErr(n.n)


def fb(n: N, c: Bool) raises BErr:
    if c:
        raise BErr(String("b", n.n))


struct C(Movable):
    var v: Int

    @implicit
    def __init__(out self, v: Int) raises AErr:
        if v < 0:
            raise AErr(v)
        self.v = v

    def __init__(out self, *, deinit move: Self):
        self.v = move.v


def take(c: C):
    print("take", c.v)


def converts(k: Int):
    try:
        take(k)
        fb(N(2), k == 2)
    except e:
        print("E", e)


struct Source(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __init__(out self, *, deinit move: Self):
        self.n = move.n

    def __iter__(self) raises AErr -> Steps:
        if self.n < 0:
            raise AErr(self.n)
        return Steps(self.n)


struct Steps(Movable):
    comptime Element = Int
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __init__(out self, *, deinit move: Self):
        self.n = move.n

    def __next__(mut self) raises StopIteration -> Int:
        if self.n == 0:
            raise StopIteration()
        self.n -= 1
        return self.n


def iterates(k: Int):
    try:
        for x in Source(k):
            print("x", x)
        fb(N(2), k == 2)
    except e:
        print("E", e)


def main():
    converts(-2)
    converts(1)
    converts(2)
    iterates(-1)
    iterates(1)
    iterates(2)
