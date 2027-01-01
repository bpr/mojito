# A body reads a module constant declared below it: a value computed by a
# function, a container display, a string, a struct, and a tuple, each also as a
# parameter argument or a default.


struct P(Copyable, Movable):
    var x: Int
    var s: String

    def __init__(out self, x: Int):
        self.x = x
        self.s = String(x)


struct Uses:
    var n: Int

    def __init__(out self, n: Int = N):
        self.n = n

    def get(self) -> Int:
        comptime if N > 2:
            return self.n + N
        else:
            return 0


def square(x: Int) -> Int:
    return x * x


def label(x: Int) -> String:
    return String(x) + "!"


def mk(x: Int) -> P:
    return P(x + 1)


def show[n: Int]() -> Int:
    return n


def numbers() -> Int:
    var total = 0
    var d = materialize[D]()
    for e in d.items():
        total += e.value
    total += materialize[L]()[1]
    return total


def words() -> String:
    return materialize[S]() + materialize[W]()[1]


def point() -> String:
    var p = materialize[Q]()
    return p.s + String(show[Q.x]())


def pair() -> Int:
    var t = materialize[T]()
    return t[0] + t[1]


comptime N = square(3)
comptime L = List([square(1), square(2), square(3)])
comptime D = {"a": square(4), "b": N}
comptime S = label(7)
comptime W = [label(1), label(2)]
comptime Q = mk(4)
comptime R = Q.x + 1
comptime T = (R, mk(R).x)


def main():
    print(numbers(), words(), Uses().get())
    print(point(), pair(), R)
