# expect: cannot be implicitly copied
# `__next__` called by name returns a reference to the element, which a `var`
# copies like any other reference result.
struct Tok(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


def main() raises:
    var ts = [Tok(1), Tok(2)]
    var it = ts.__iter__()
    var x = it.__next__()
    print(x.v)
