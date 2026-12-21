# Nested `try`s are lowered innermost first: before a `return` leaving
# both, the inner `finally` stands ahead of the outer one.
def g(x: Int):
    pass


def f(c: Bool) -> Int:
    try:
        try:
            if c:
                return 1
        finally:
            g(1)
    finally:
        g(2)
    return 3


def main():
    _ = f(True)
