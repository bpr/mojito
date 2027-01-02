# A call evaluates every argument in source order, then converts and copies each
# in parameter order: a function's, a method's, a subscript's, and an operator's.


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

struct O(Movable):
    var v: Int
    @implicit
    def __init__(out self, var a: A):
        self.v = a.v
        print("O from", a.v)
    def __deinit__(deinit self):
        print("end O", self.v)

def a(v: Int) -> A:
    return A(v)
def n(v: Int) -> Int:
    print("n", v)
    return v
def rr(x: W, y: Int):
    print("rr", x.v, y)
def r2(x: W, y: W):
    print("r2", x.v, y.v)
def o2(var x: W, var y: W):
    print("o2", x.v, y.v)
def oo(x: O, y: O):
    print("oo", x.v, y.v)
struct M(Movable):
    var z: Int
    def __init__(out self):
        self.z = 0
    def take(self, x: W, y: Int):
        print("take", x.v, y)
    def __getitem__(self, x: W, y: Int) -> Int:
        return x.v + y
    def __add__(self, x: W) -> Int:
        return x.v
def mk() -> M:
    print("mk")
    return M()

def main():
    print("-- rr"); rr(a(1), n(2))
    print("-- r2"); r2(a(1), a(2))
    print("-- r2 kw"); r2(y=a(1), x=a(2))
    print("-- o2"); o2(a(1), a(2))
    print("-- oo"); oo(a(1), a(2))
    print("-- take"); mk().take(a(1), n(2))
    print("-- sub"); print(mk()[a(1), n(2)])
    print("-- add"); print(mk() + a(1))
    var x = A(7)
    print("-- rr place"); rr(x, n(2))
    print("-- oo place"); oo(x, a(3))
    print("-- r2 kw place"); r2(y=x, x=a(3))
