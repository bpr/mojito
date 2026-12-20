@always_inline("nodebug")
def cnt(*xs: Int) -> Int:
    return len(xs)


def caller() -> Int:
    return cnt(1, 2, 3)


def main():
    print(caller())
