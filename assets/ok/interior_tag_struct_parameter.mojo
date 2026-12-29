# An interior origin's tag is a struct's own parameter, which each instance
# binds, in a `ref` result and in a trait's witness.
from std.os import abort


trait Tagged:
    def at[
        n: StringLiteral, o: Origin
    ](self, p: Pointer[Int, o]) -> ref[o._get_owned_interior[n]] Int:
        ...


struct View[tag: StringLiteral, o: Origin](Tagged):
    var p: Pointer[Int, Self.o]

    def __init__(out self, p: Pointer[Int, Self.o]):
        self.p = p

    def get(self) -> ref[Self.o._get_owned_interior[Self.tag]] Int:
        abort("no element")

    def at[
        m: StringLiteral, q: Origin
    ](self, p: Pointer[Int, q]) -> ref[q._get_owned_interior[m]] Int:
        abort("no element")


def main():
    var x = 1
    var y = 3
    var view = View["element"](Pointer(to=x))
    if x == 2:
        print(view.get())
        print(view.at["key"](Pointer(to=y)))
    print(view.p[])
