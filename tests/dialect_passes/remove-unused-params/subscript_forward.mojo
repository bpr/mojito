@fieldwise_init
struct Arr[n: Int](ImplicitlyCopyable):
    var v: Int


@fieldwise_init
struct Grid[n: Int](ImplicitlyCopyable):
    var k: Int

    def __getitem__(self, a: Arr[Self.n]) -> Int:
        return self.k * 2


@fieldwise_init
struct Pair[n: Int](ImplicitlyCopyable):
    var k: Int

    def __getitem__(self, i: Int, a: Arr[Self.n]) -> Int:
        return self.k + i


struct Ring[n: Int](ImplicitlyCopyable):
    var k: Int

    def __init__(out self, k: Int):
        self.k = k

    def __getitem__(self, o: Arr[Self.n]) -> Int:
        if self.k > 0:
            return Ring[Self.n](self.k - 1)[o]
        return 9


def fwd_get[n: Int](g: Grid[n], a: Arr[n]) -> Int:
    return g[a]


def fwd_multi[n: Int](p: Pair[n], i: Int, a: Arr[n]) -> Int:
    return p[i, a]


def main():
    var a = Arr[2](5)
    print(fwd_get(Grid[2](3), a), fwd_multi(Pair[2](3), 4, a), Ring[2](3)[a])
