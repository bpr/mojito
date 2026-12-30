# A function whose parameters are all origins is a runtime value, of one type
# with another of the same signature, whatever each names its origin.


def one[o: ImmOrigin](ref[o] a: Int) -> Int:
    return a


def two[p: ImmOrigin](ref[p] a: Int) -> Int:
    return a + 1


def main():
    var x = 3
    var f = one
    print(f(x))
    f = two
    print(f(x))
