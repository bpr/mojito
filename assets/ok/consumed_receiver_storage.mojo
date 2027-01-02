# A receiver a method consumes is the storage of its operand: the slot a `^`
# names, a temporary where it lies, a copy the check made, or the value of a
# trivial type.
struct L(Copyable, ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v
        print("L", v)

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy L", self.v)

    def __init__(out self, *, deinit move: Self):
        self.v = move.v
        print("move L", self.v)

    def __deinit__(deinit self):
        print("end L", self.v)

    def de(deinit self, k: Int) -> Int:
        print("de", self.v, k)
        return self.v

    def ow(var self, k: Int) -> Int:
        print("ow", self.v, k)
        return self.v

    def rd(self, k: Int) -> Int:
        print("rd", self.v, k)
        return self.v

    def mt(mut self, k: Int) -> Int:
        self.v += k
        print("mt", self.v, k)
        return self.v

    @staticmethod
    def st(k: Int) -> Int:
        print("st", k)
        return k


@fieldwise_init
struct T(Copyable, ImplicitlyCopyable, Movable, TrivialRegisterPassable):
    var v: Int

    def de(deinit self, k: Int) -> Int:
        return self.v * 10 + k

    def ow(var self, k: Int) -> Int:
        return self.v * 10 + k


struct H(Movable):
    var x: L
    var t: T

    def __init__(out self, v: Int):
        self.x = L(v)
        self.t = T(v)


def n(k: Int) -> Int:
    print("n", k)
    return k


def l(v: Int) -> L:
    return L(v)


def mk(v: Int) -> H:
    return H(v)


def eat(var p: L) -> Int:
    return p^.de(n(1))


def eatmut(mut p: L) -> Int:
    var r = p^.de(n(2))
    p = L(40)
    return r


def setv(mut h: H) -> Int:
    h.x.v += 100
    h.t.v += 1
    return 2


def main() raises:
    var h = H(3)
    print("-- triv de")
    print(h.t.de(h.t.v), h.t^.de(h.t.v))
    print("-- triv mut")
    print(h.t.ow(setv(h)), h.t.de(setv(h)))
    print("-- de field copy")
    print(h.x.de(n(5)))
    print("-- ow field mut")
    print(h.x.ow(setv(h)))
    print("-- rd field mut")
    print(h.x.rd(n(h.x.v)))
    print("-- mt self arg")
    print(h.x.mt(h.x.v))
    print("-- temp de")
    print(l(7).de(n(6)))
    print("-- temp ow")
    print(l(7)^.ow(n(6)))
    print("-- static temp")
    print(l(8).st(n(1)))
    print("-- static place")
    print(h.x.st(n(1)))
    print("-- temp field rd")
    print(mk(9).x.rd(n(3)))
    print("-- temp field ow")
    print(mk(9).x.ow(n(3)))
    print("-- temp field triv")
    print(mk(9).t.ow(n(3)))
    print("-- owned param")
    print(eat(l(10)))
    var q = l(20)
    print("-- mut param")
    print(eatmut(q), q.v)
    print("-- hat")
    print(q^.de(n(4)))
    var c = True
    print("-- cond recv")
    print((l(1) if c else l(2)).rd(n(1)))
    print("-- cond de")
    print((l(1) if c else l(2)).de(n(1)))
