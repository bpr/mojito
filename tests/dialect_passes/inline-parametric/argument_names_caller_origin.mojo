# `View.read` is inlined at `View[Pointer[Int, a], b]`, whose element holds the
# caller's origin `a`, numbered as `View`'s own origin `o` is. Each parameter is
# replaced once, so `a` stays in the element, and only `Self.o` becomes `b`.
struct View[T: ImplicitlyCopyable, o: ImmOrigin](Copyable):
    var at: Pointer[Self.T, Self.o]

    def __init__(out self, at: Pointer[Self.T, Self.o]):
        self.at = at

    @always_inline
    def read(self) -> Self.T:
        return self.at[]


def nested[
    a: MutOrigin, b: ImmOrigin
](view: View[Pointer[Int, a], b]) -> Int:
    var inner = view.read()
    return inner[]


def main():
    var m = 1
    var p = Pointer(to=m)
    print(nested(View(Pointer(to=p))))
