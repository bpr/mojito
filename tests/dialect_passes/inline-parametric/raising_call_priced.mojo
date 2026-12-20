@no_inline
def h(x: Int) raises -> Int:
    return x


@always_inline
def under_bound(x: Int) raises -> Int:
    return h(x) + x + x + x + x + x + x


@always_inline
def over_bound(x: Int) raises -> Int:
    return h(x) + x + x + x + x + x + x + x


def caller(x: Int) raises -> Int:
    return under_bound(x) + over_bound(x)


def main() raises:
    print(caller(2))
