# An argument read through a reference is loaded after every argument is
# evaluated, so it sees what a later one writes; the call returning the reference
# runs where it is written.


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
    def bump(mut self) -> Int:
        self.v += 10
        print("bump", self.v)
        return self.v
struct W(Copyable, ImplicitlyCopyable, Movable):
    var v: Int
    @implicit
    def __init__(out self, a: A):
        self.v = a.v
        print("W from", a.v)
    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy W", self.v)
    def __deinit__(deinit self):
        print("end W", self.v)
def a(v: Int) -> A:
    return A(v)
def n(v: Int) -> Int:
    print("n", v)
    return v
def rr(x: W, y: Int):
    print("rr", x.v, y)
def two(x: Int, y: Int):
    print("two", x, y)
def inc(mut x: Int) -> Int:
    x += 1
    print("inc", x)
    return 10
def mp(mut p: Int):
    two(p, inc(p))
def rp(ref p: Int, mut q: A):
    two(p, q.bump())
def pick(ref x: Int) -> ref[x] Int:
    print("pick")
    return x
struct C(Movable):
    var v: Int
    def __init__(out self):
        self.v = 5
    def get(ref self) -> ref[self.v] Int:
        print("get")
        return self.v
    def __getitem__(ref self, i: Int) -> ref[self.v] Int:
        print("item", i)
        return self.v
def main():
    var v = 1
    print("-- mut param"); mp(v)
    ref r = v
    print("-- ref binding"); two(r, inc(v))
    print("-- free ref call"); two(pick(v), n(2))
    print("-- free ref call mutated"); two(pick(v), inc(v))
    var c = C()
    print("-- method ref"); two(c.get(), n(2))
    print("-- method ref mutated"); two(c.get(), inc(c.v))
    print("-- item mutated"); two(c[n(1)], inc(c.v))
