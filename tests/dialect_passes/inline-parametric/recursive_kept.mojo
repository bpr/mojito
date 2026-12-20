@always_inline("nodebug")
def spin(x: Int) -> Int:
    if x <= 0:
        return 0
    return bounce(x - 1)


def bounce(x: Int) -> Int:
    return spin(x)


def recursive_kept(x: Int) -> Int:
    return spin(x)


def main():
    print(recursive_kept(3))
