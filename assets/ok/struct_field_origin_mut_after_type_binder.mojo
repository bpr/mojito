# A field whose struct type reads `Self`'s origin binder after a type
# binder keeps `Self`'s `mut` in the struct's own members, its synthesized
# destructor and copy constructor among them.
@fieldwise_init
struct Inner[m: Bool, //, T: Movable, o: Origin[mut=m]](Copyable):
    var p: Pointer[Int, Self.o]


@fieldwise_init
struct ByAlias[om: Bool, //, T: Movable, oo: Origin[mut=om]](Copyable):
    comptime Field = Inner[Self.T, Self.oo]
    var inner: Self.Field
    var name: String

    def mutable(self) -> Bool:
        return Self.om


@fieldwise_init
struct Direct[dm: Bool, //, T: Movable, do: Origin[mut=dm]](Copyable):
    var inner: Inner[Self.T, Self.do]
    var name: String


def main():
    var x = 5
    var y = 7
    var a = ByAlias(Inner[String](Pointer(to=x)), "a")
    var d = Direct(Inner[Int](Pointer(to=y)), "d")
    print(a.inner.p[], a.name, a.mutable(), d.inner.p[], d.name)
    var b = a.copy()
    var e = d.copy()
    print(b.inner.p[] + e.inner.p[], b.name + e.name)
