# Overload ranking takes a reference result for the place it refers to, not for
# an owned value, so the `read` overload is the better one. A candidate that
# loses the ranking asks for no copy of its argument.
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


def pick(t: Tok) -> String:
    return "read"


def pick(var t: Tok) -> String:
    return "owned"


def main():
    var h = Holder(3)
    print(pick(h.get()), pick(h.t), pick(Tok(1)))
    print("kept", h.t.v)
