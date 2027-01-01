# The body of an `if case` is a block inside the pattern's bindings, so it may
# declare a name the pattern binds.
def first(t: Tuple[Int, Int]):
    if case (1, var a) = t:
        var a = "body"
        print(a)
    elif case (2, a) = t:
        var a = a + 10
        print("two", a)
    else:
        print("none")


def main():
    first((1, 2))
    first((2, 3))
    first((3, 4))
