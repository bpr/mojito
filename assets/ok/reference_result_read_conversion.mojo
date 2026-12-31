# A reference result an `@implicit` initializer takes by `read` is lent to it
# where it lies, so its type needs no copy: as a declaration's value, an
# argument, and a raised value.
struct Tok(Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


struct Holder(Movable):
    var t: Tok

    def __init__(out self, v: Int):
        self.t = Tok(v)

    def get(ref self) -> ref[self.t] Tok:
        return self.t


struct Seen(Movable):
    var n: Int

    @implicit
    def __init__(out self, t: Tok):
        self.n = t.v


def show(s: Seen):
    print("show", s.n)


def fail(h: Holder) raises Seen:
    raise h.get()


def main():
    var h = Holder(3)
    var x: Seen = h.get()
    print("declared", x.n)
    show(h.get())
    try:
        fail(h)
    except e:
        print("raised", e.n)
    print("kept", h.t.v)
