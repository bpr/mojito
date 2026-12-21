# A `finally` ending in a `return` replaces each exit it is copied before;
# nothing binds the value the replaced `return` carried, which
# `check-lifetimes` destroys, as upstream's `CheckLifetimes` does.
def g(x: Int):
    pass


def f(c: Bool) -> Int:
    try:
        if c:
            return 1
        g(1)
    finally:
        g(2)
        return 3


def main():
    _ = f(True)
