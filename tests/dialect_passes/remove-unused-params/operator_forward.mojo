@fieldwise_init
struct Arr[n: Int](ImplicitlyCopyable):
    var v: Int


@fieldwise_init
struct Grid[n: Int](ImplicitlyCopyable):
    var k: Int

    def __add__(self, o: Arr[Self.n]) -> Int:
        return self.k + 1

    def __sub__(self, o: Arr[Self.n]) -> Int:
        return self.k - o.v


struct Ring[n: Int](ImplicitlyCopyable):
    var k: Int

    def __init__(out self, k: Int):
        self.k = k

    def __add__(self, o: Arr[Self.n]) -> Int:
        if self.k > 0:
            return Ring[Self.n](self.k - 1) + o
        return 7


def fwd_add[n: Int](g: Grid[n], a: Arr[n]) -> Int:
    return g + a


def fwd_sub[n: Int](g: Grid[n], a: Arr[n]) -> Int:
    return g - a


def main():
    var a = Arr[2](5)
    print(fwd_add(Grid[2](3), a), fwd_sub(Grid[2](3), a), Ring[2](3) + a)
