@fieldwise_init
struct Arr[n: Int](ImplicitlyCopyable):
    var v: Int


def fv[n: Int](*args: Arr[n], k: Int) -> Int:
    return k


def fw(*args: Int, k: Int) -> Int:
    return k


def fpre[n: Int](a: Arr[n], *args: Int) -> Int:
    return len(args)


def fo[n: Int](var *args: Arr[n], k: Int) -> Int:
    return k


def fused(*args: Int) -> Int:
    return len(args)


def main():
    var a = Arr[2](5)
    print(fv(a, a, k=1), fw(1, 2, k=3), fpre(a, 1, 2), fo(a, a, k=4), fused(1, 2, 3))
