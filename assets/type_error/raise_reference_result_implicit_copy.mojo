# expect: cannot be implicitly copied
# The error slot owns the value `raise` puts in it, so a raised reference result
# is copied.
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


def fail(h: Holder) raises Tok:
    raise h.get()


def main():
    var h = Holder(3)
    try:
        fail(h)
    except e:
        print(e.v)
