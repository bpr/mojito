# Each error that passes through a `finally` keeps its type, as upstream's
# `emitErrorForwardingHandlers` gives the `try` a handler for each type its
# body raises, so the clause of an enclosing `try` that names the type takes it.
# A raise of a literal passes on its materialized type. `wraps` lets one of two
# types out of the function as it is and converts the other on its way.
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


def run(k: Int):
    try:
        try:
            if k == 1:
                raise "one"
            fa(N(1), k == 2)
            fb(N(2), k == 3)
        finally:
            print("fin")
    except AErr as a:
        print("A", a)
    except BErr as b:
        print("B", b)
    except e:
        print("E", e)


def wraps(k: Int) raises BErr:
    try:
        fa(N(1), k == 1)
        fb(N(2), k == 2)
    finally:
        print("wrapped")


def main():
    for k in range(4):
        run(k)
    for k in range(3):
        try:
            wraps(k)
        except e:
            print("W", e)
