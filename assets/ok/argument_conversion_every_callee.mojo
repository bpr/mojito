# Every kind of callee converts its arguments once all are evaluated: a variadic, a
# constructor, a callable value, a nested function, and a defaulted parameter.


struct A(Copyable, ImplicitlyCopyable, Movable):
    var v: Int
    def __init__(out self, v: Int):
        self.v = v
        print("A", v)
    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy A", self.v)
    def __deinit__(deinit self):
        print("end A", self.v)
struct W(Movable):
    var v: Int
    @implicit
    def __init__(out self, a: A):
        self.v = a.v
        print("W from", a.v)
    def __deinit__(deinit self):
        print("end W", self.v)
def a(v: Int) -> A:
    return A(v)
def n(v: Int) -> Int:
    print("n", v)
    return v
def va(*xs: W):
    print("va", len(xs))
def dflt(x: W, y: Int = 3, z: Int = 4):
    print("dflt", x.v, y, z)
struct C(Movable):
    var k: Int
    def __init__(out self):
        self.k = 0
    def __getitem__(self, i: Int) -> Int:
        print("get", i)
        return self.k
    def __setitem__(mut self, i: Int, w: Int):
        print("set", i, w)
        self.k = w
struct P(Movable):
    var w: W
    def __init__(out self, w: A):
        self.w = w
struct Q(Movable):
    var x: Int
    def __init__(out self, x: W, y: Int):
        self.x = x.v
        print("Q")
    def __call__(self, x: W, y: Int):
        print("call", x.v, y)
def main():
    print("-- variadic"); va(a(1), a(2), a(3))
    print("-- default"); dflt(a(1), z=n(9))
    var c = C()
    print("-- setitem"); c[n(1)] = n(5)
    print("-- ctor"); var q = Q(a(1), n(2))
    print("-- callable"); q(a(1), n(2))
    def inner(x: W, y: Int) {}:
        print("inner", x.v, y)
    print("-- nested"); inner(a(1), n(2))
    print("-- field"); var p = P(a(4)); p.w = a(6)
    var x = A(1)
    print("-- cond arg"); dflt(x if n(1) > 0 else a(2), n(3))
    print("-- and"); print(n(1) > 0 and n(0) > 0)
    print("-- done")
