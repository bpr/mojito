# expect: cannot be implicitly copied
# Overloads are ranked before an argument is copied: the exact `Int` match is
# selected, and its copy then fails. The other candidate is not tried.
struct Tok(Copyable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


def pick(var t: Tok, n: Int) -> String:
    return "owned"


def pick(t: Tok, n: Float64) -> String:
    return "read"


def main():
    var t = Tok(3)
    print(pick(t, 1))
    print(t.v)
