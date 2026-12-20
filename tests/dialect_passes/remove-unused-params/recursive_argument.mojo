@fieldwise_init
struct Arr[n: Int](Copyable):
    var v: SIMD[DType.int64, Self.n]


def frec[n: Int](a: Arr[n], k: Int) -> Int:
    if k == 0:
        return 0
    return frec(a, k - 1) + 1


def main():
    var a = Arr[2](SIMD[DType.int64, 2](1, 2))
    print(frec(a, 3))
