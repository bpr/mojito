@fieldwise_init
struct Arr[n: Int](Copyable):
    var v: SIMD[DType.int64, Self.n]


def fa[n: Int](a: Arr[n]) -> Int:
    return 3


def fav[n: Int](var a: Arr[n]) -> Int:
    return 3


def fs[n: Int](a: Arr[n]) -> Int:
    return Int(a.v[0])


def g(x: Int, y: Int) -> Int:
    return y


def main():
    var a = Arr[2](SIMD[DType.int64, 2](1, 2))
    print(fa(a), fav(a.copy()), fs(a), g(1, 2))
