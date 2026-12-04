# expect: no constructor overload matches
# A construction over a `ref self` receiver builds the instance at the
# receiver's own `mut`, which may be mutable, so it reaches an immutable
# instance only through a converting constructor; `View` declares none, so
# the call is rejected, as at the pin.
struct View[mut: Bool, //, origin: Origin[mut=mut]](ImplicitlyCopyable):
    var _data: Pointer[Box, Self.origin]

    def __init__(out self, ref [Self.origin] src: Box):
        self._data = Pointer(to=src)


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


def main():
    var b = Box(7)
    _ = b.lent()
