# A named `out` result is the caller's storage, so returning it runs no
# move initializer, inlined or not; a move into new storage (`var g = f^`,
# `return c^` from a local) runs it once, as at the pin.
struct C(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, deinit move: Self):
        print("move")
        self.v = move.v


def make(out c: C):
    c = C(7)


@always_inline
def make_inline(out c: C):
    c = C(8)


def make_local() -> C:
    var c = C(10)
    return c^


def main():
    var b = make()
    print(b.v)
    var e = make_inline()
    print(e.v)
    var f = C(9)
    var g = f^
    print(g.v)
    var h = make_local()
    print(h.v)
