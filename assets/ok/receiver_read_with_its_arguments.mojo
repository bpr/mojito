# A receiver is operand 0 of its call: written first, then converted and
# loaded with the arguments. An owned one is copied once they are evaluated, a
# temporary stays where it lies.
struct A(Copyable, ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v
        print("A", v)

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy A", self.v)

    def __init__(out self, *, deinit move: Self):
        self.v = move.v
        print("move A", self.v)

    def __deinit__(deinit self):
        print("end A", self.v)

    def rd(self, k: Int) -> Int:
        print("rd", self.v, k)
        return self.v

    def mt(mut self, k: Int) -> Int:
        self.v += k
        print("mt", self.v, k)
        return self.v

    def ow(var self, k: Int) -> Int:
        print("ow", self.v, k)
        return self.v

    def de(deinit self, k: Int) -> Int:
        print("de", self.v, k)
        return self.v


def n(v: Int) -> Int:
    print("n", v)
    return v


def a(v: Int) -> A:
    return A(v)


def set(mut x: A) -> Int:
    x.v += 100
    print("set", x.v)
    return 3


struct H(Movable):
    var f: A

    def __init__(out self, v: Int):
        self.f = A(v)

    def get(ref self) -> ref[self.f] A:
        print("get")
        return self.f


def main():
    var x = A(1)
    var h = H(5)
    print("-- read place")
    _ = x.rd(n(2))
    print("-- read mutated")
    _ = x.rd(set(x))
    print("-- mut")
    _ = x.mt(n(2))
    print("-- var place")
    _ = x.ow(n(2))
    print("-- var mutated")
    _ = x.ow(set(x))
    print("-- deinit copy")
    _ = x.copy().de(n(2))
    print("-- field read")
    _ = h.f.rd(n(2))
    print("-- field var")
    _ = h.f.ow(n(2))
    print("-- field var mutated")
    _ = h.f.ow(set(h.f))
    print("-- temp read")
    _ = a(7).rd(n(2))
    print("-- temp var")
    _ = a(7).ow(n(2))
    print("-- temp deinit")
    _ = a(7).de(n(2))
    print("-- temp var hat")
    _ = a(8)^.ow(n(2))
    print("-- get read")
    _ = h.get().rd(n(2))
    print("-- get read mutated")
    _ = h.get().rd(set(h.f))
    print("-- get mut")
    _ = h.get().mt(n(2))
    print("-- get var")
    _ = h.get().ow(n(2))
    print("-- hat var")
    _ = x^.ow(n(2))
    var y = A(9)
    print("-- hat deinit")
    _ = y^.de(n(2))
