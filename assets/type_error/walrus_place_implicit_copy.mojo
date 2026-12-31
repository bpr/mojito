# expect: cannot be implicitly copied
# A walrus stores its value in the variable it names, so a place is copied.
struct Tok(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


struct Holder(Movable):
    var t: Tok

    def __init__(out self, v: Int):
        self.t = Tok(v)

    def get(ref self) -> ref[self.t] Tok:
        return self.t


def main():
    var h = Holder(3)
    var y = Tok(1)
    print((y := h.t).v)
    print(h.t.v)
