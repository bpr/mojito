# A trivial `finally` is copied nowhere; its region becomes one
# `hlcf.unreachable` block.
def g(x: Int):
    pass


def f(c: Bool) -> Int:
    try:
        if c:
            return 1
        g(1)
    finally:
        pass
    return 2


def main():
    _ = f(True)
