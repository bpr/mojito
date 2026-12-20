@always_inline("nodebug")
def add_one(x: Int) -> Int:
    return x + 1


@always_inline
def twice(x: Int) -> Int:
    return add_one(add_one(x))


def chain(x: Int) -> Int:
    return twice(x)


def main():
    print(chain(3))
