@no_inline
def h(mut x: Int) -> Int:
    return x


@always_inline
def under_bound(x: Int) -> Int:
    var y = x
    var r = h(y)
    return r + x + x + x + x + x + x + x + x + x


@always_inline
def over_bound(x: Int) -> Int:
    var y = x
    var r = h(y)
    return r + x + x + x + x + x + x + x + x + x + x


def caller(x: Int) -> Int:
    return under_bound(x) + over_bound(x)


def main():
    print(caller(2))
