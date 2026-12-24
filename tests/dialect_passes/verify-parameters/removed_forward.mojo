# An argument and a parameter `mojito.body` records as removed are read by
# nothing but a call whose callee is recorded to have removed them too, and a
# removed parameter by a struct argument no layout reads.
#
# The module is the one `lower-lit` leaves (`lower-semantic-cf`,
# `check-lifetimes`, `lower-lit`), with both records written by hand.
# `removed_argument_forward_unrecorded` and
# `removed_parameter_forward_unrecorded` leave out what `ignores` removed, and
# `removed_argument_used` records the argument `ignores` returns.
struct Box[n: Int]:
    def __init__(out self):
        pass


@no_inline
def ignores[n: Int, k: Int](a: Int, b: Int, x: Box[k]) -> Int:
    return b


@no_inline
def forwards[n: Int](a: Int, b: Int, x: Box[n]) -> Int:
    return ignores[n, n](a, b, x)


def main():
    print(forwards[3](1, 2, Box[3]()))
