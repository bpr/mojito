# A module alias applying a builtin conversion (`W[3]` converting `3`
# through `N`'s `@implicit` builtin `__init__`) folds the conversion wherever
# a signature reads the alias first, so `W3` and `W[3]` are one type.
struct N(ImplicitlyCopyable, TrivialRegisterPassable):
    var v: Int

    @implicit
    @always_inline("builtin")
    def __init__(out self, v: Int, /):
        self.v = v


struct W[n: N](ImplicitlyCopyable, TrivialRegisterPassable):
    var x: Int

    @always_inline("builtin")
    def __init__(out self, x: Int):
        self.x = x


comptime W3 = W[3]


@always_inline("builtin")
def get(w: W3) -> Int:
    return w.x


def take(w: W[3]) -> Int:
    return w.x + 1


def main():
    comptime w = W3(5)
    print(get(w))
    print(take(w))
