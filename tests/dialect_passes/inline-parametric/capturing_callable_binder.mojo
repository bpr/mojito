@always_inline("nodebug")
def apply[F: def(Int) -> Int](f: F, x: Int) -> Int:
    return f(x)


def outer(k: Int) -> Int:
    def plus(y: Int) {k} -> Int:
        return y + k

    return apply(plus, 3)


def main():
    print(outer(4))
