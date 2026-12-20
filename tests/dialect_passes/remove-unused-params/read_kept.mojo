def sig_only[n: Int](x: SIMD[DType.int64, n]) -> Int:
    return 7


def ret_only[T: Copyable & Deinitable](x: Int) -> Int:
    var l = List[T]()
    return x + len(l)


def leaf[n: Int]() -> Int:
    return 1


def mid[n: Int]() -> Int:
    return leaf[n]()


def main():
    print(sig_only[2](SIMD[DType.int64, 2](1, 2)), ret_only[Int](3), mid[4]())
