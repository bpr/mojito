# A `return` inside the `try` leaves it: the `finally` is copied before it,
# and before the `lit.try_yield` ending the `else` stub.
def g(x: Int):
    pass


def f(c: Bool) -> Int:
    try:
        if c:
            return 1
        g(2)
    finally:
        g(3)
    return 4


def main():
    _ = f(True)
