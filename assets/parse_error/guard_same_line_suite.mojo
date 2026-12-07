# A `guard` is a statement of its own line, never a same-line suite.
# expect: 'guard' statement must be on its own line
def f(c: Bool, d: Bool) -> Int:
    if c: guard d else:
        return 1
    return 0


def main():
    print(f(True, True))
