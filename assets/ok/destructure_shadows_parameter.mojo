# A destructured leaf that shadows a parameter is a binding of its own, in a
# statement and in a loop target.


def in_branch(a: Int, t: Tuple[String, Int]):
    if a > 0:
        var a, b = t
        print(a, b)
    print(a)


def in_loop(a: Int, l: List[Tuple[String, Int]]):
    for a, b in l:
        print(a, b)
    print(a)


def nested(a: Int, t: Tuple[Int, Tuple[String, Int]]):
    if a > 0:
        var b, (a, c) = t
        print(a, b, c)
    print(a)


def main():
    in_branch(1, ("z", 9))
    in_loop(2, [("s", 2), ("t", 3)])
    nested(3, (4, ("n", 5)))
