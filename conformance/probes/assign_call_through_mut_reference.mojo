# The pin destroys the old value of a place assigned through a `mut`
# reference before the call that initializes it in place: `reset(w)` prints
# "del 6" then "init 9", and `w.reset(4)` prints "del 3" then "init 4".
# Mojito runs the call first.
struct D(Movable):
    var v: Int

    def __init__(out self, v: Int):
        print("init", v)
        self.v = v

    def __init__(out self, *, deinit move: Self):
        self.v = move.v

    def __deinit__(deinit self):
        print("del", self.v)

    def reset(mut self, v: Int):
        self = Self(v)


def reset(mut d: D):
    d = D(9)


def main():
    var w = D(6)
    reset(w)
    print("w", w.v)
    var x = D(3)
    x.reset(4)
    print("x", x.v)
