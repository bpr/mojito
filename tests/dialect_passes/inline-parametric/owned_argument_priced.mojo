@no_inline
def take(var a: Int) -> Int:
    return a


@always_inline
def under_bound(x: Int) -> Int:
    var s = take(x)
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    return s


@always_inline
def over_bound(x: Int) -> Int:
    var s = take(x)
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    s += x
    return s


def caller(x: Int) -> Int:
    return under_bound(x) + over_bound(x)


def main():
    print(caller(2))
