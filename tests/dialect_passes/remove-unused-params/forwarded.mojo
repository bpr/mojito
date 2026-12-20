def leaf[n: Int]() -> Int:
    return 1


def mid[n: Int]() -> Int:
    return leaf[n]()


def expr_fwd[n: Int]() -> Int:
    return leaf[n + 1]()


def div_fwd[n: Int]() -> Int:
    return leaf[10 // n]()


def tleaf[T: AnyType]() -> Int:
    return 3


def tmid[T: AnyType]() -> Int:
    return tleaf[T]()


def mixed[n: Int]() -> Int:
    return leaf[n]() + n


def dleaf[a: Int, b: Int = a]() -> Int:
    return b


def dmid[x: Int]() -> Int:
    return dleaf[x, 2]()


def rec[n: Int](k: Int) -> Int:
    if k == 0:
        return leaf[n]()
    return rec[n](k - 1)


def main():
    print(mid[1](), expr_fwd[2](), div_fwd[3](), tmid[Int]())
    print(mixed[4](), dmid[5](), rec[6](2))
