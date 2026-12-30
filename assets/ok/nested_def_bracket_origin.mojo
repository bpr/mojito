# A nested `def`'s own origin parameter bound in brackets, at a call and in a
# function value, inside functions that declare others.


def counting(x: Int) -> Int:
    def inner[o: MutOrigin](p: Pointer[Int, o]) -> Int:
        p[] += 1
        return p[] * 10

    var y = x
    return inner[origin_of(y)](Pointer(to=y)) + y


def valued[k: Int](x: Int) -> Int:
    def inner[mut: Bool, //, o: Origin[mut=mut]](p: Pointer[Int, o]) -> Int:
        return p[] + k

    var y = x
    var f = inner[o=ImmOrigin(origin_of(y))]
    var g = inner[o=origin_of(y)]
    return f(Pointer(to=y)) * 100 + g(Pointer(to=y))


def over_enclosing[m: Bool, //, o: Origin[mut=m]](p: Pointer[Int, o]) -> Int:
    def inner[t: Origin[mut=m]](q: Pointer[Int, t]) -> Int:
        return q[] + 1

    def other[k: Bool, //, t: Origin[mut=k]](q: Pointer[Int, t]) -> Int:
        return q[] + 2

    return inner(p) * 10000 + other(p) * 100 + inner[o](p)


def main():
    var y = 5
    print(counting(4))
    print(valued[3](4))
    print(over_enclosing(Pointer(to=y)))
