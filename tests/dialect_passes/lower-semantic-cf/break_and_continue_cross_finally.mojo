# A `break` and a `continue` of the loop around the `try` leave it: the
# `finally` is copied before each, and before the `else` stub's
# `lit.try_yield`.
def g(x: Int):
    pass


def f(c: Bool, d: Bool):
    while True:
        try:
            if c:
                break
            if d:
                continue
            g(1)
        finally:
            g(2)


def main():
    f(True, False)
