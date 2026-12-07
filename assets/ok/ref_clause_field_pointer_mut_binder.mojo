# A field of a declared `ref[o]` parameter or receiver over `o:
# Origin[mut=m]` is a place at `m`: a pointer over it (`Pointer(to=x.a)`,
# `Pointer[Int, origin_of(x.a)]`, `self.items.unsafe_ptr()`) is as mutable
# as the caller's argument, and a struct over that pointer records `m`.
struct S(Copyable, Movable):
    var a: Int
    var items: List[Int]

    def __init__(out self, a: Int):
        self.a = a
        self.items = [10, 20, 30]

    def cursor[sm: Bool, //, so: Origin[mut=sm]](ref[so] self):
        var c = Cursor(Pointer(to=self.a))
        c.show()

    def view[
        ms: Bool, //, os: Origin[mut=ms]
    ](ref[os] self) -> Span[Int, origin_of(self.items)._get_owned_interior["element"]]:
        var p = self.items.unsafe_ptr()
        print(p.mut)
        return Span[Int, origin_of(self.items)._get_owned_interior["element"]](
            unsafe_ptr=p, length=len(self.items)
        )


struct Cursor[mut: Bool, //, o: Origin[mut=mut]]:
    var p: Pointer[Int, Self.o]

    def __init__(out self, p: Pointer[Int, Self.o]):
        self.p = p

    def show(self):
        print(Self.mut, self.p[])


def field[xm: Bool, //, xo: Origin[mut=xm]](ref[xo] x: S):
    var c = Cursor(Pointer(to=x.a))
    c.show()
    var p: Pointer[Int, origin_of(x.a)] = Pointer(to=x.a)
    print(p[], p.mut, xm)


def main():
    var s = S(1)
    field(s)
    s.cursor()
    var v = s.view()
    print(len(v), v[1])
    read_only(s)


def read_only(s: S):
    field(s)
    s.cursor()
    var v = s.view()
    print(len(v), v[2])
