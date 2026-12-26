# A conditional expression on a parameter value is an `hlcf.comptime_if`. One
# whose value the parser folded has a dead arm, whose code becomes one
# `hlcf.unreachable`; one still open keeps both arms.
def g() -> Int:
    return 1


def h() -> Int:
    return 2


def folded() -> Int:
    return g() if False else h()


def open_parameter[c: Bool]() -> Int:
    return g() if c else h()


def main():
    print(folded(), open_parameter[True]())
