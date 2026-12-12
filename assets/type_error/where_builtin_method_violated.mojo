# expect: violated constraint
# A `where` clause over an `@always_inline("builtin")` method's call is its
# folded body, which a concrete call decides, as the pin does.
struct L(TrivialRegisterPassable):
    var v: Int

    @always_inline("builtin")
    def __init__(out self, v: Int):
        self.v = v

    @always_inline("builtin")
    def small(self) -> Bool:
        return self.v < 3


def bounded[l: L]() -> Int where l.small():
    return l.v


def main():
    print(bounded[L(5)]())
