@always_inline("nodebug")
def checked(x: Int) raises -> Int:
    if x < 0:
        raise Error("negative")
    if x > 100:
        raise Error("too large")
    return x


def raising_caller(x: Int) raises -> Int:
    return checked(x)


def main() raises:
    print(raising_caller(4))
