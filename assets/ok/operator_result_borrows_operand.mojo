# An operator is the call of its dunder, so a result whose type names an
# operand's origin keeps that operand alive as the method's result does:
# plain, reflected, and prefix, over an owner, a view, a temporary, and an
# element of a list. Each owner prints when it is destroyed.


struct Owner(Movable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __deinit__(deinit self):
        print("del", self.n)

    def __add__(self, k: Int) -> View[origin_of(self)]:
        return View(Pointer(to=self), k)

    def __radd__(self, k: Int) -> View[origin_of(self)]:
        return View(Pointer(to=self), k * 10)

    def __neg__(self) -> View[origin_of(self)]:
        return View(Pointer(to=self), -1)


struct View[origin: Origin[mut=False]](Copyable, Movable):
    var p: Pointer[Owner, Self.origin]
    var k: Int

    def __init__(out self, p: Pointer[Owner, Self.origin], k: Int):
        self.p = p
        self.k = k

    def __add__(self, k: Int) -> Self:
        return Self(self.p, self.k + k)

    def __radd__(self, k: Int) -> Self:
        return Self(self.p, self.k + k * 10)

    def __neg__(self) -> Self:
        return Self(self.p, -self.k)

    def get(self) -> Int:
        return self.p[].n + self.k


struct Bind(Copyable, Movable):
    var k: Int

    def __init__(out self, k: Int):
        self.k = k

    def __mul__[o: Origin[mut=False]](self, ref[o] src: Owner) -> View[o]:
        return View(Pointer(to=src), self.k)


struct Cells(Movable):
    var cells: List[Int]

    def __init__(out self):
        self.cells = [1, 2, 3]

    def __deinit__(deinit self):
        print("del cells")

    def __rsub__(self, k: Int) -> Span[Int, origin_of(self.cells)._get_owned_interior["element"]]:
        return Span(self.cells)


def take(v: View[_]) -> Int:
    print("take")
    return v.get()


def plain():
    var a = Owner(1)
    var r = a + 1
    print("plain")
    print(r.get())


def reflected():
    var a = Owner(2)
    var r = 1 + a
    print("reflected")
    print(r.get())


def prefix():
    var a = Owner(3)
    var r = -a
    print("prefix")
    print(r.get())


def over_views():
    var a = Owner(4)
    var v = a + 0
    var r = -(1 + (v + 2))
    print("views")
    print(r.get())


def arguments():
    var a = Owner(5)
    print(take(a + 1))
    var b = Owner(6)
    print(take(1 + b))
    print(take(-Owner(7)))


def bound_origin():
    var a = Owner(8)
    var t = Bind(2)
    var r = t * a
    print("bound")
    print(r.get())


def element():
    var l = List[Owner]()
    l.append(Owner(9))
    var r = 1 + l[0]
    print("element")
    print(r.get())


def iterated():
    var w = Cells()
    for c in 0 - w:
        print(c)


def main():
    plain()
    reflected()
    prefix()
    over_views()
    arguments()
    bound_origin()
    element()
    iterated()
