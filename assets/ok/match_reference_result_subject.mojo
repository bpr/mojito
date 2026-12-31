# A `match` or `if case` over a reference result matches the
# referent where it lies: nothing is copied, and `case ref` writes through.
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


def main():
    var h = Holder(3)
    match h.get():
        case q:
            print("read", q.v)
    match h.get():
        case ref q:
            q.v = 9
    print("written", h.t.v)
    if case ref q = h.get():
        q.v += 1
    print("written", h.t.v)
