# The address builtins over a call's reference result take the reference the
# call returned, and a field below one is reached through it.
from std.memory import alloc


struct N(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, deinit take: Self):
        self.v = take.v
        print("move", self.v)

    def __deinit__(deinit self):
        print("del", self.v)


struct P(Movable):
    var a: Int
    var n: N

    def __init__(out self, a: Int):
        self.a = a
        self.n = N(a)


def bump(mut v: Int):
    v += 1


def through(p: Pointer[Int, MutUntrackedOrigin]):
    bump(__get_litref_as_mvalue(__get_mvalue_as_litref(p[])))


def fields(mut q: P):
    var r = __get_mvalue_as_litref(q.a)
    __get_litref_as_mvalue(r) += 5
    print(__get_litref_as_mvalue(r))
    print(q.a)


def pairs(xs: List[P]) -> Int:
    var r = __get_mvalue_as_litref(xs[0].a)
    return __get_litref_as_mvalue(r)


def main():
    var q = P(3)
    fields(q)
    var xs: List[P] = []
    xs.append(P(8))
    print(pairs(xs))
    print((q.a := 7) + q.a)
    var t = (1, "b", 2.5)
    print(t[0], t[1], t[2])
    print((q.n := N(9)).v)
