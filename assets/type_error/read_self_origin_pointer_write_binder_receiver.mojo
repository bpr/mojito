# A read-self method's `origin_of(self)` pointer stays read-only when the
# receiver is a `ref[o]` argument over a mutable origin binder.
# expect: expression must be mutable in assignment ('immutable reference returned by '__getitem__'')
struct Plain:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def iptr(self) -> Pointer[Int, origin_of(self)]:
        return Pointer(to=self.x).unsafe_origin_cast[origin_of(self)]()


def poke[o: MutOrigin](ref[o] h: Plain):
    var q = h.iptr()
    q[] = 9


def main():
    var h = Plain(1)
    poke(h)
    print(h.x)
