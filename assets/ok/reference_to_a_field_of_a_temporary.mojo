# A reference to a field of a value that a call, a subscript, or an accessor pair's
# getter returns keeps the whole value until its last use, and the field is
# destroyed once, with the value around it. So does an argument read by address.
struct K(ImplicitlyCopyable, Movable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v

    def __init__(out self, *, copy: Self):
        self.v = copy.v
        print("copy K", self.v)

    def __deinit__(deinit self):
        print("del K", self.v)


struct P(ImplicitlyCopyable, Movable):
    var x: Int
    var k: K

    def __init__(out self, x: Int):
        self.x = x
        self.k = K(x)

    def __init__(out self, *, copy: Self):
        self.x = copy.x
        self.k = copy.k
        print("copy P", self.x)

    def __deinit__(deinit self):
        print("del P", self.x)

    def __iadd__(mut self, k: K):
        print("iadd", k.v)
        self.x += k.v


struct Alone(Movable):
    var p: P

    def __init__(out self):
        self.p = P(1)

    def __getitem__(self, i: Int) -> P:
        print("get", i)
        return self.p.copy()


struct Pair(Movable):
    var p: P

    def __init__(out self):
        self.p = P(2)

    def __getitem__(self, i: Int) -> P:
        print("get", i)
        return self.p.copy()

    def __setitem__(mut self, i: Int, var p: P):
        print("set", i, p.x)
        self.p = p^


def rhs(i: Int) -> Int:
    print("rhs", i)
    return i


def refers(ref k: K, n: Int):
    print("refers", k.v, n)


def reads(k: K, n: Int):
    print("reads", k.v, n)


def adds(mut x: Int, n: Int):
    x += n


def main() raises:
    var alone = Alone()
    var pair = Pair()
    refers(P(5).k, rhs(1))
    refers(alone[1].k, rhs(1))
    refers(pair[1].k, rhs(1))
    reads(P(5).k, rhs(1))
    reads(alone[1].k, rhs(1))
    reads(pair[1].k, rhs(1))
    ref bound = alone[2].k
    print(bound.v)
    ref paired = pair[2].k
    paired.v = 7
    print(paired.v)
    var pointer = Pointer(to=pair[3].x)
    print(pointer[])
    pair[4] += pair[5].k
    adds(pair[6].x, rhs(3))
    print("end")
