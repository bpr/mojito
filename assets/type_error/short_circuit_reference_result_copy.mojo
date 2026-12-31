# expect: cannot be implicitly copied
# `or` yields the operand it selects as an owned value, so a reference result
# it selects is copied.
struct Tok(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __bool__(self) -> Bool:
        return self.v != 0


struct Holder(Movable):
    var t: Tok

    def __init__(out self, v: Int):
        self.t = Tok(v)

    def get(ref self) -> ref[self.t] Tok:
        return self.t


def main():
    var h = Holder(3)
    var t = h.get() or Tok(1)
    print(t.v)
