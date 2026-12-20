@always_inline("nodebug")
def checked(x: Int) raises -> Int:
    if x > 100:
        raise Error("too large")
    return x


def raising_caller(x: Int) raises -> Int:
    var y = checked(x)
    return y * 2


def main() raises:
    print(raising_caller(4))
