@fieldwise_init
struct Arr[n: Int](Copyable):
    var v: SIMD[DType.int64, Self.n]


def apply(f: def(Int) thin -> Int) -> Int:
    return f(4)


def outer(k: Int) -> Int:
    def inner(a: Int) -> Int:
        return 3

    def cap(x: Int) {k} -> Int:
        return k + 1

    return inner(1) + cap(5)


def g[n: Int](x: Arr[n]) -> Int:
    def ign(y: Int) -> Int:
        return 3

    return apply(ign) + ign(9)


def h[n: Int](x: Arr[n]) -> Int:
    def only(y: Int) -> Int:
        return 3

    return only(9)


def main():
    var a = Arr[2](SIMD[DType.int64, 2](1, 2))
    print(outer(1), g(a), h(a))
