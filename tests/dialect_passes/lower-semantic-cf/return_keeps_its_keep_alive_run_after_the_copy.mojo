# A `return` inside a loop over a list keeps the loop's iterator alive
# through the return: the `finally` is copied ahead of the
# `lit.ownership_use` run ending the block (R828).
def g(x: Int):
    pass


def f(items: List[Int]) -> Int:
    for x in items:
        try:
            if x > 1:
                return x
        finally:
            g(x)
    return 0


def main():
    _ = f([1, 2, 3])
