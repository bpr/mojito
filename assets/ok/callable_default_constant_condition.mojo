# A callable parameter's default selects by a constant of its declaration's
# scope, an integer testing as its `Bool`.
comptime ZERO = 0
comptime TWO: Int = 2
comptime OFF = False


def one_more(x: Int) -> Int:
    return x + 1


def two_more(x: Int) -> Int:
    return x + 2


def by_literal[f: def(Int) thin -> Int = one_more if ZERO else two_more]() -> Int:
    return f(10)


def by_int[f: def(Int) thin -> Int = one_more if TWO else two_more]() -> Int:
    return f(10)


def by_bool[f: def(Int) thin -> Int = one_more if OFF else two_more]() -> Int:
    return f(10)


def by_local() -> Int:
    comptime ZERO = 1

    def inner[
        f: def(Int) thin -> Int = one_more if ZERO else two_more
    ]() {} -> Int:
        return f(10)

    return inner()


def main():
    print(by_literal(), by_int(), by_bool(), by_local())
