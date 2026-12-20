@always_inline("nodebug")
def c(x: Int) -> Int:
    if x < 0:
        return 0
    return x


@always_inline("nodebug")
def b(x: Int) -> Int:
    if x > 10:
        return 10
    return c(x)


def a(x: Int) -> Int:
    return b(x)


def main():
    print(a(4), a(-4), a(40))
