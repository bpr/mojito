# A construction over a lent receiver builds the instance its `ref`
# argument lends, at the receiver's own `mut`, as at the pin: passed where
# an immutable instance is expected, it converts through the struct's
# implicit immutable view, under `ref self`, `self`, and `mut self` alike.
struct View[mut: Bool, //, origin: Origin[mut=mut]](ImplicitlyCopyable):
    var _data: Pointer[Box, Self.origin]

    def __init__(out self, ref [Self.origin] src: Box):
        self._data = Pointer(to=src)

    @implicit
    def __init__[
        other_mut: Bool, //, other_origin: Origin[mut=other_mut]
    ](
        other: View[other_origin],
        out self: View[ImmOrigin(other_origin)],
    ):
        self = rebind[View[ImmOrigin(other_origin)]](other)

    def get(self) -> Int:
        return self._data[].x


struct Reader[o: ImmOrigin](ImplicitlyCopyable):
    var view: View[Self.o]

    def __init__(out self, view: View[Self.o]):
        self.view = view


struct Box:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def lent(ref self) -> Reader[ImmOrigin(origin_of(self))]:
        return Reader[ImmOrigin(origin_of(self))](View(self))

    def read(self) -> Reader[ImmOrigin(origin_of(self))]:
        return Reader[ImmOrigin(origin_of(self))](View(self))

    def mutated(mut self) -> Reader[ImmOrigin(origin_of(self))]:
        return Reader[ImmOrigin(origin_of(self))](View(self))


def main():
    var b = Box(7)
    print(b.lent().view.get())
    print(b.read().view.get())
    b.x = 8
    print(b.mutated().view.get())
    var c = Box(9)
    var v: View[ImmOrigin(origin_of(c))] = View(c)
    print(v.get())
