# An overloaded function's name is no place a subscript stores through.
# expect: expression must be mutable in assignment
def f(x: Int) -> Int:
    return x


def f(x: Bool) -> Bool:
    return x


def main():
    f[0] = 1
