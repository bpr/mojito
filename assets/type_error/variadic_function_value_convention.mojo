# How a collector takes its arguments is part of the function's type, so a
# function owning them does not assign to a variable of one reading them.
# expect: expected def(*Int) thin -> Int, found def(var *Int) thin -> Int


def total(*xs: Int) -> Int:
    return len(xs)


def own(var *xs: Int) -> Int:
    return len(xs)


def main():
    var f = total
    f = own
    print(f(1, 2))
