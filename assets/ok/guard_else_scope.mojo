# The names a `guard` binds reach the rest of the block and not its `else`,
# which sees an outer name they hide and may declare one of its own.
def outer(t: Tuple[Int, Int], a: Int) -> Int:
    if t[0] > 0:
        guard case (1, var a) = t else:
            print("else sees", a)
            return -1
        print("after sees", a)
        return a
    return 0


def own(t: Tuple[Int, Int]) -> Int:
    guard case (1, var a) = t else:
        var a = "mine"
        print(a)
        return -1
    return a


def main():
    print(outer((1, 2), 10))
    print(outer((3, 2), 10))
    print(own((1, 2)))
    print(own((3, 2)))
