# A builtin `__init__` whose body constructs through another builtin
# `__init__` (`self = Self(from_int)`) folds to the fields that one stores,
# and folding it leaves no fact on its own body: a run-time call of it
# (`L(from_int=x)`) still reads its argument at run time.
struct L(ImplicitlyCopyable, TrivialRegisterPassable):
    var v: Int

    @implicit
    @always_inline("builtin")
    def __init__(out self, v: Int, /):
        self.v = v

    @always_inline("builtin")
    def __init__(out self, *, from_int: Int):
        self = Self(from_int)


def main():
    comptime q = L(from_int=3)
    print(q.v)
    var x = 4
    print(L(from_int=x).v)
