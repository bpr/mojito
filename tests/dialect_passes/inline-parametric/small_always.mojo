@always_inline
def small(x: Int) -> Int:
    if x < 100:
        return x + 1
    return x


@always_inline
def wide(x: Int) -> Int:
    return x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x + x


def small_always(x: Int) -> Int:
    return small(x) + wide(x)


def main():
    print(small_always(2))
