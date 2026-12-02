# A bare `ref` argument, `ref self`, and a `ref[_]` clause declare
# upstream's implicit `x_is_mut` and `x_is_origin` binders, which each call
# binds from the place it lends: a pointer to the argument is as mutable as
# the caller's place, a struct built over it records that mutability, and
# `origin_of(x)` is the binder the pointer's type names.
#
# Expected output:
#   True
#   True
#   False
#   False
#   False
#   False
#   True
#   True
#   True
#   False
#   5
#   3
#   3
#   True
#   True
#   1
#   True
#   1


struct Cursor[mut: Bool, //, o: Origin[mut=mut]]:
    var p: Pointer[Int, Self.o]

    def __init__(out self, p: Pointer[Int, Self.o]):
        self.p = p

    def show(self):
        print(Self.mut)


struct S:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def m(ref self):
        print(Pointer(to=self).mut)

    def c(ref self):
        Cursor(Pointer(to=self.x)).show()


def r(ref x: Int):
    print(Pointer(to=x).mut)


def rc(ref x: Int):
    Cursor(Pointer(to=x)).show()


def a(ref[_] x: Int):
    print(Pointer(to=x).mut)


def read_caller(s: S, x: Int):
    s.m()
    r(x)
    s.c()
    rc(x)


def f(ref x: Int) -> Int:
    var p: Pointer[Int, origin_of(x)] = Pointer(to=x)
    return p[]


struct W:
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def whole(ref self) -> Pointer[W, origin_of(self)]:
        return Pointer(to=self)

    def p(ref self) -> Pointer[Int, origin_of(self)]:
        return Pointer(to=self.x).unsafe_origin_cast[origin_of(self)]()


trait HasM:
    def m(ref self) -> Int:
        ...


struct A(HasM):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def m(ref self) -> Int:
        print(Pointer(to=self).mut)
        return self.x


def call[T: HasM](ref t: T) -> Int:
    return t.m()


def main():
    var s = S(1)
    var x = 2
    s.m()
    r(x)
    var s2 = S(1)
    var x2 = 2
    read_caller(s2, x2)
    s.c()
    rc(x)
    var y = 2
    a(y)

    def read_a(z: Int):
        a(z)

    read_a(y)
    var five = 5
    print(f(five))
    var w = W(3)
    print(w.whole()[].x)
    print(w.p()[])

    def inner(ref z: Int):
        print(Pointer(to=z).mut)

    inner(y)
    var t = A(1)
    print(call(t))
    print(t.m())
