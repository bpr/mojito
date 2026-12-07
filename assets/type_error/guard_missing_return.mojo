# A `guard`'s continuation is the rest of its block: a function with a
# result whose body ends in a guard does not return on the path where the
# condition holds.
# expect: 'f' does not return a value on every path
def f(c: Bool) -> Int:
    guard c else:
        return 0


def main():
    print(f(True))
