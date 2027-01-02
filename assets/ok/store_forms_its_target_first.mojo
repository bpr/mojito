# An assignment forms its target before it evaluates its value: the operands of
# a subscript or a call in the target run first, a getter that returns a
# reference among them, and a setter last.
struct P(ImplicitlyCopyable, Movable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __init__(out self, *, copy: Self):
        self.x = copy.x
        print("copy", self.x)


struct Pair(Movable):
    var p: P

    def __init__(out self):
        self.p = P(1)

    def __getitem__(self, i: Int) -> P:
        print("get", i)
        return P(self.p.x)

    def __setitem__(mut self, i: Int, var p: P):
        print("set", i, p.x)
        self.p = p^


struct Row(Movable):
    var a: Int
    var b: Int
    var pair: Pair

    def __init__(out self):
        self.a = 1
        self.b = 2
        self.pair = Pair()

    def __getitem__(ref self, i: Int) -> ref[self.a, self.b] Int:
        print("ref get", i)
        if i == 0:
            return self.a
        return self.b

    def itself(ref self) -> ref[self] Self:
        print("itself")
        return self


def idx(i: Int) -> Int:
    print("idx", i)
    return i


def rhs(i: Int) -> Int:
    print("rhs", i)
    return i


def main():
    var row = Row()
    print("-- setter")
    row.pair[idx(0)] = P(rhs(1))
    print("-- field of a pair")
    row.pair[idx(1)].x = rhs(2)
    print("-- reference")
    row[idx(0)] = rhs(3)
    print("-- below a call")
    row.itself().b = rhs(4)
    print(row.a, row.b)
    print("-- a pair below a call")
    row.itself().pair[idx(2)].x = rhs(5)
    print("-- element")
    var ps: List[P] = [P(1), P(2)]
    ps[idx(1)].x = rhs(6)
    print(ps[0].x, ps[1].x)
    print("-- tuple")
    var n = 0
    row.pair[idx(3)].x, n = (rhs(7), rhs(8))
    print(n)
    print("-- walrus")
    print((row.pair[idx(4)].x := rhs(9)) + 1)
    print((row[idx(1)] := rhs(10)) + 1, row.b)
