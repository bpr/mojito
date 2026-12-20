@always_inline("nodebug")
def count[*Ts: Movable](*args: *Ts) -> Int:
    return len(args)


def two(a: Int, b: Bool) -> Int:
    return count(a, b)


def main():
    print(two(1, True))
