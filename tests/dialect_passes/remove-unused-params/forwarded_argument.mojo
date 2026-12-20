@fieldwise_init
struct Arr[n: Int](Copyable):
    var v: SIMD[DType.int64, Self.n]


def fa[n: Int](a: Arr[n]) -> Int:
    return 3


def fav[n: Int](var a: Arr[n]) -> Int:
    return 5


def fwd[n: Int](a: Arr[n]) -> Int:
    return fa(a) + 1


def fkw[n: Int](a: Arr[n]) -> Int:
    return fa(a=a) + 3


def fmove[n: Int](var a: Arr[n]) -> Int:
    return fav(a^) + 2


def fcopy[n: Int](a: Arr[n]) -> Int:
    return fav(a.copy()) + 1


def fi(x: Int, y: Int) -> Int:
    return y


def fwdi(x: Int, y: Int) -> Int:
    return fi(x, y) + 1


def main():
    var a = Arr[2](SIMD[DType.int64, 2](1, 2))
    print(fwd(a), fkw(a), fmove(a.copy()), fcopy(a), fwdi(1, 2))
