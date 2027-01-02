# A later argument that raises leaves an earlier one unconverted and destroyed.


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
def boom(v: Int) raises -> Int:
    print("boom", v)
    if v > 0:
        raise Error("bad")
    return v
def rr(x: W, y: Int):
    print("rr", x.v, y)
def oo(x: O, y: Int):
    print("oo", x.v, y)
def main():
    try:
        rr(A(1), boom(0))
        rr(A(2), boom(1))
    except e:
        print("caught", e)
    try:
        oo(A(3), boom(0))
        oo(A(4), boom(1))
    except e:
        print("caught", e)
