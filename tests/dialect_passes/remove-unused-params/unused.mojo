def f[n: Int]() -> Int:
    return 1


def g[T: AnyType, k: Int](x: Int) -> Int:
    return x + k


def default_only[a: Int, b: Int = a]() -> Int:
    return b


def main():
    print(f[3]())
    print(g[Int, 2](5))
    print(default_only[4]())
