# expect: use of uninitialized value 'x'
# An argument borrowed in a register aliases nothing, but the call still uses
# its source, so a sibling argument may not transfer it, as at the pin.
struct P(RegisterPassable):
    var v: Int

    def __init__(out self, v: Int):
        self.v = v


def total(a: P, var b: P) -> Int:
    return a.v + b.v


def main():
    var x = P(3)
    print(total(x, x^))
