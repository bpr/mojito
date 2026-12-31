# expect: cannot be implicitly copied
# The middle of a comparison chain is evaluated once and read by both links, so
# a reference result there is copied.
struct Tok(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __lt__(self, other: Self) -> Bool:
        return self.v < other.v


struct Holder(Movable):
    var t: Tok

    def __init__(out self, v: Int):
        self.t = Tok(v)

    def get(ref self) -> ref[self.t] Tok:
        return self.t


def main():
    var h = Holder(3)
    print(Tok(1) < h.get() < Tok(5))
